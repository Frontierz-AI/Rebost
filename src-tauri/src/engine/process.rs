//! llama-server process hygiene: logs, ports, leftover PIDs, archive unpack.

use anyhow::{Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncBufReadExt;

use super::pin::is_llama_server_file_name;

pub(crate) const USER_AGENT: &str = concat!(
    "Rebost/",
    env!("CARGO_PKG_VERSION"),
    " (local-first open-source desktop AI; https://github.com/Frontierz-AI/Rebost)"
);

pub(crate) fn is_compute_failure(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("compute error")
        || lower.contains("insufficient memory")
        || lower.contains("outofmemory")
        || lower.contains("failed to decode")
}

/// The chat template rejected the message list itself, so the shape of the
/// list is what has to change before trying again.
pub(crate) fn is_template_failure(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("jinja") || lower.contains("chat template")
}

pub(crate) const ENGINE_LOG_MAX_LINES: usize = 1_000;
const ENGINE_LOG_TRIM_EVERY: usize = 200;

pub(crate) fn trim_log_file(path: &Path, max_lines: usize) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let count = text.lines().count();
    if count <= max_lines {
        return;
    }
    let keep: String = text
        .lines()
        .rev()
        .take(max_lines)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .flat_map(|line| [line, "\n"])
        .collect();
    let _ = crate::paths::atomic_write(path, keep);
}

pub(crate) async fn pipe_to_log(reader: impl tokio::io::AsyncRead + Unpin, log_path: PathBuf) {
    use tokio::io::BufReader;
    trim_log_file(&log_path, ENGINE_LOG_MAX_LINES);
    let mut lines = BufReader::new(reader).lines();
    let mut since_trim = 0usize;
    while let Ok(Some(line)) = lines.next_line().await {
        echo_engine_line(&line);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
        since_trim += 1;
        if since_trim >= ENGINE_LOG_TRIM_EVERY {
            trim_log_file(&log_path, ENGINE_LOG_MAX_LINES);
            since_trim = 0;
        }
    }
}

fn echo_engine_line(line: &str) {
    let lower = line.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("fail") || lower.contains("panic") {
        log::error!(target: "llama", "{line}");
        return;
    }
    if lower.contains("load")
        || lower.contains("listen")
        || lower.contains("metal")
        || lower.contains("vulkan")
        || lower.contains("cuda")
        || lower.contains("opencl")
        || lower.contains("warn")
    {
        log::info!(target: "llama", "{line}");
    }
}

pub(crate) fn engine_log_tail(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return "(no engine.log yet)".into();
    };
    let lines: Vec<&str> = text.lines().rev().take(40).collect();
    if lines.is_empty() {
        "(engine.log empty)".into()
    } else {
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    }
}

pub(crate) fn free_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

/// Unpack a gzip tar or zip, skipping `..` path components.
pub(crate) fn unpack_engine_archive(archive: &Path, extract_dir: &Path) -> Result<()> {
    if archive_is_zip(archive)? {
        unpack_zip(archive, extract_dir)
    } else {
        unpack_tar_gz(archive, extract_dir)
    }
}

fn archive_is_zip(archive: &Path) -> Result<bool> {
    let mut file = std::fs::File::open(archive).context("open engine archive")?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).context("read archive magic")?;
    Ok(&magic == b"PK")
}

fn unpack_tar_gz(archive: &Path, extract_dir: &Path) -> Result<()> {
    let archive_file = std::fs::File::open(archive)?;
    let tar = flate2::read::GzDecoder::new(archive_file);
    let mut archive_reader = tar::Archive::new(tar);
    for entry in archive_reader.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;
        if path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        entry.unpack_in(extract_dir)?;
    }
    Ok(())
}

fn unpack_zip(archive: &Path, extract_dir: &Path) -> Result<()> {
    let archive_file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(archive_file).context("read zip engine archive")?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let Some(relative) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        if relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        let out = extract_dir.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut dest = std::fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut dest)?;
    }
    Ok(())
}

/// Locate `llama-server` / `llama-server.exe` after unpack. Prefers the
/// shallowest match so a nested copy does not win over the real binary.
/// Let llama-server find the Visual C++ runtime on Windows. The official
/// llama.cpp builds import `MSVCP140.dll` and `VCRUNTIME140.dll` without
/// shipping them, and a fresh Windows may not have them installed. The
/// installer puts them next to `rebost.exe`, so that folder joins the
/// engine's `PATH`. Windows searches `PATH` after the system folders, so an
/// installed runtime still wins.
pub(crate) fn use_app_runtime(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        let app_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        if let Some(path) = app_dir.and_then(|dir| path_with_first(std::env::var_os("PATH"), &dir))
        {
            command.env("PATH", path);
        }
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// `dir` first, then the existing `PATH` entries without repeating it.
#[cfg(any(windows, test))]
fn path_with_first(current: Option<std::ffi::OsString>, dir: &Path) -> Option<std::ffi::OsString> {
    let mut dirs = vec![dir.to_path_buf()];
    if let Some(current) = current {
        dirs.extend(std::env::split_paths(&current).filter(|entry| entry != dir));
    }
    std::env::join_paths(dirs).ok()
}

pub(crate) fn find_llama_server(root: &Path) -> Option<PathBuf> {
    let mut best: Option<PathBuf> = None;
    let mut best_depth = usize::MAX;
    find_llama_server_walk(root, 0, &mut best, &mut best_depth);
    best
}

fn find_llama_server_walk(
    dir: &Path,
    depth: usize,
    best: &mut Option<PathBuf>,
    best_depth: &mut usize,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_llama_server_walk(&path, depth + 1, best, best_depth);
            continue;
        }
        if is_llama_server_file_name(path.file_name()) && depth < *best_depth {
            *best_depth = depth;
            *best = Some(path);
        }
    }
}

fn pid_file(data_dir: &Path, role: &str) -> PathBuf {
    data_dir.join("engine").join(format!("{role}.pid"))
}

pub(crate) fn write_server_pid(data_dir: &Path, role: &str, pid: u32) {
    let path = pid_file(data_dir, role);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(&path, format!("{pid}\n")) {
        log::warn!("write llama-server pid: {error}");
    }
}

/// Every pid file under `engine/`, with the pid it names.
fn recorded_pids(data_dir: &Path) -> Vec<(PathBuf, u32)> {
    let Ok(entries) = std::fs::read_dir(data_dir.join("engine")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pid"))
        .filter_map(|path| {
            let pid = std::fs::read_to_string(&path).ok()?.trim().parse().ok()?;
            Some((path, pid))
        })
        .collect()
}

/// Kill leftover llama-server processes that this copy of Rebost did not start.
///
/// The fast path is the PID each server wrote last. If none was written
/// (upgrade from a build that never wrote one, or a spawn that crashed
/// first), scan for `llama-server` binaries under this app-data directory.
/// A server this process started is stopped by its owner, never here, so
/// restarting Chat leaves the search servers running.
pub(crate) fn kill_stale_llama_servers(data_dir: &Path) {
    let recorded = recorded_pids(data_dir);
    if recorded.is_empty() {
        kill_orphans_under_data_dir(data_dir);
        return;
    }
    for (path, pid) in recorded {
        if started_here(pid) {
            continue;
        }
        kill_recorded_pid(data_dir, pid);
        let _ = std::fs::remove_file(&path);
    }
}

fn kill_recorded_pid(data_dir: &Path, pid: u32) {
    if !process_is_our_llama(data_dir, pid) {
        return;
    }
    log::info!("stopping leftover llama-server pid {pid}");
    force_kill_pid(pid);
    wait_until_dead(pid);
}

fn kill_orphans_under_data_dir(data_dir: &Path) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let Ok(mut sys) = System::new() else {
        log::warn!("could not list processes to stop leftover llama-server");
        return;
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let pids: Vec<u32> = sys
        .processes()
        .iter()
        .filter(|(_, process)| {
            is_our_llama_server(process, data_dir) && process.parent() != Some(own_pid())
        })
        .map(|(pid, _)| pid.as_u32())
        .collect();
    for pid in pids {
        log::info!("stopping leftover llama-server pid {pid} (no pid file)");
        force_kill_pid(pid);
        wait_until_dead(pid);
    }
}

fn wait_until_dead(pid: u32) {
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while process_is_alive(pid) {
        if std::time::Instant::now() >= deadline {
            log::error!("llama-server pid {pid} ignored SIGKILL");
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !process_is_alive(pid) {
        log::info!("all leftover llama-server processes have exited");
    }
}

fn process_is_our_llama(data_dir: &Path, pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let pid = Pid::from_u32(pid);
    let Ok(mut sys) = System::new() else {
        return false;
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    sys.process(pid)
        .is_some_and(|process| is_our_llama_server(process, data_dir))
}

fn own_pid() -> sysinfo::Pid {
    sysinfo::Pid::from_u32(std::process::id())
}

fn started_here(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let pid = Pid::from_u32(pid);
    let Ok(mut sys) = System::new() else {
        return false;
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    sys.process(pid).and_then(|process| process.parent()) == Some(own_pid())
}

fn process_is_alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};

    let pid = Pid::from_u32(pid);
    // Without a process list, stop waiting rather than spin until the deadline.
    let Ok(mut sys) = System::new() else {
        return false;
    };
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).is_some()
}

fn is_our_llama_server(process: &sysinfo::Process, data_dir: &Path) -> bool {
    if let Some(exe) = process.exe() {
        if exe.starts_with(data_dir) && is_llama_server_file_name(exe.file_name()) {
            return true;
        }
    }
    let marker = data_dir.to_string_lossy();
    let cmd = process.cmd();
    cmd.iter()
        .any(|part| part.to_string_lossy().contains("llama-server"))
        && cmd
            .iter()
            .any(|part| part.to_string_lossy().contains(marker.as_ref()))
}

pub(crate) fn force_kill_pid(pid: u32) {
    #[cfg(unix)]
    {
        // SAFETY: SIGKILL on this pid and its process group. The pid came from
        // a llama-server we spawned (or a stale one under our app-data path).
        // Negative pid is POSIX killpg; the child is started in its own group.
        unsafe {
            extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            let pid = pid as i32;
            kill(pid, 9);
            kill(-pid, 9);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_folder_goes_first_on_path_once() {
        let app = std::env::temp_dir().join("rebost-app");
        let other = std::env::temp_dir().join("other");
        let current = std::env::join_paths([other.clone(), app.clone()]).unwrap();
        let path = path_with_first(Some(current), &app).unwrap();
        assert_eq!(
            std::env::split_paths(&path).collect::<Vec<_>>(),
            [app.clone(), other]
        );
        let alone = path_with_first(None, &app).unwrap();
        assert_eq!(std::env::split_paths(&alone).collect::<Vec<_>>(), [app]);
    }

    #[test]
    fn free_port_is_ephemeral() {
        let a = free_port().unwrap();
        assert!(a > 1024);
    }

    #[test]
    fn compute_failure_detects_known_strings() {
        assert!(is_compute_failure("Compute error: failed to decode"));
        assert!(!is_compute_failure("ok"));
    }

    #[test]
    fn trim_log_keeps_the_last_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine.log");
        let body: String = (0..20).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&path, body).unwrap();
        trim_log_file(&path, 5);
        let kept = std::fs::read_to_string(&path).unwrap();
        assert_eq!(kept.lines().count(), 5);
        assert!(kept.contains("line 19"));
        assert!(!kept.contains("line 0"));
        trim_log_file(&path, 5);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 5);
    }

    fn write_targz(path: &Path, files: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
        let mut builder = tar::Builder::new(encoder);
        for (name, bytes) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *bytes).unwrap();
        }
        builder.finish().unwrap();
    }

    fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in files {
            zip.start_file(*name, options).unwrap();
            use std::io::Write;
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn unpack_targz_finds_nested_llama_server() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("engine.tar.gz");
        write_targz(
            &archive,
            &[
                ("build/llama-server", b"fake-bin"),
                ("build/libllama.so", b"lib"),
            ],
        );
        let extract = dir.path().join("out");
        std::fs::create_dir_all(&extract).unwrap();
        unpack_engine_archive(&archive, &extract).unwrap();
        let found = find_llama_server(&extract).unwrap();
        assert_eq!(found.file_name().unwrap(), "llama-server");
        assert!(found.parent().unwrap().ends_with("build"));
    }

    #[test]
    fn unpack_zip_finds_root_llama_server_exe() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("engine.zip");
        write_zip(
            &archive,
            &[
                ("llama-server.exe", b"fake-exe"),
                ("ggml-vulkan.dll", b"dll"),
            ],
        );
        let extract = dir.path().join("out");
        std::fs::create_dir_all(&extract).unwrap();
        unpack_engine_archive(&archive, &extract).unwrap();
        let found = find_llama_server(&extract).unwrap();
        assert_eq!(found.file_name().unwrap(), "llama-server.exe");
        assert_eq!(found.parent().unwrap(), extract.as_path());
    }

    #[test]
    fn pid_files_roundtrip_per_role() {
        let dir = tempfile::tempdir().unwrap();
        write_server_pid(dir.path(), "llama-server", 4242);
        write_server_pid(dir.path(), "llama-server-embed", 4343);
        let mut pids: Vec<u32> = recorded_pids(dir.path())
            .into_iter()
            .map(|(_, pid)| pid)
            .collect();
        pids.sort();
        assert_eq!(pids, [4242, 4343]);
    }

    #[test]
    fn kill_stale_clears_dead_pid_files() {
        let dir = tempfile::tempdir().unwrap();
        write_server_pid(dir.path(), "llama-server", 999_999_999);
        write_server_pid(dir.path(), "llama-server-rerank", 999_999_998);
        kill_stale_llama_servers(dir.path());
        assert!(recorded_pids(dir.path()).is_empty());
    }

    #[test]
    fn kill_stale_without_pid_file_does_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        kill_stale_llama_servers(dir.path());
        assert!(!pid_file(dir.path(), "llama-server").exists());
    }

    #[cfg(unix)]
    #[test]
    fn kill_stale_leaves_servers_this_process_started() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("llama-server");
        std::fs::write(&server, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = std::process::Command::new(&server).spawn().unwrap();
        write_server_pid(dir.path(), "llama-server-embed", child.id());
        kill_stale_llama_servers(dir.path());
        assert!(child.try_wait().unwrap().is_none());
        assert_eq!(recorded_pids(dir.path()).len(), 1);
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn unpack_zip_skips_parent_dir_entries() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("slip.zip");
        write_zip(&archive, &[("../outside.bin", b"nope"), ("ok.txt", b"yes")]);
        let extract = dir.path().join("out");
        std::fs::create_dir_all(&extract).unwrap();
        unpack_engine_archive(&archive, &extract).unwrap();
        assert!(!dir.path().join("outside.bin").exists());
        assert!(extract.join("ok.txt").exists());
    }
}
