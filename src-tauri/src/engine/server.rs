//! Start a llama-server child for Chat or search: the per-launch API key in
//! its environment, its output in a log file, and a pid file per role so a
//! copy left behind by a crash is stopped at the next launch.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::{Child, Command};

use super::process::{
    pipe_to_log, trim_log_file, use_app_runtime, write_server_pid, ENGINE_LOG_MAX_LINES,
};

pub(crate) use super::process::{force_kill_pid, free_port};

pub(crate) struct Launch<'a> {
    pub binary: &'a Path,
    pub api_key: &'a str,
    /// Every argument, `--host 127.0.0.1 --port <port>` included.
    pub args: Vec<String>,
    /// Pid file name under `engine/`, one per server that can run at once.
    pub role: &'a str,
    pub log: PathBuf,
}

pub(crate) fn spawn(data_dir: &Path, launch: Launch<'_>) -> Result<Child> {
    if let Some(dir) = launch.log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    trim_log_file(&launch.log, ENGINE_LOG_MAX_LINES);

    let mut command = Command::new(launch.binary);
    crate::host::use_desktop_env(command.as_std_mut());
    use_app_runtime(command.as_std_mut());
    // In the environment, not argv, so the process list does not show it.
    command.env("LLAMA_API_KEY", launch.api_key);
    if let Some(home) = launch.binary.parent() {
        command.current_dir(home);
    }
    command
        .args(&launch.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command.spawn().context("spawn llama-server")?;
    if let Some(pid) = child.id() {
        write_server_pid(data_dir, launch.role, pid);
    }
    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(pipe_to_log(stdout, launch.log.clone()));
    }
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(pipe_to_log(stderr, launch.log));
    }
    Ok(child)
}

/// `/health` answers once the weights are loaded.
pub(crate) async fn health_ok(client: &reqwest::Client, port: u16) -> bool {
    let url = format!("http://127.0.0.1:{port}/health");
    matches!(
        client.get(&url).timeout(Duration::from_secs(2)).send().await,
        Ok(response) if response.status().is_success()
    )
}
