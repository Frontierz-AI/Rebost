//! Download, verify, and unpack the pinned llama.cpp archive.

use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};

use super::download;
use super::pin::{
    current_engine_pin, extract_dir_name, llama_server_file_name, preferred_engine_pin,
    runtime_for, EnginePin, ENGINE_OPTIONAL_PINS, ENGINE_PINS, ENGINE_RELEASE,
};
use super::process::unpack_engine_archive;
use super::{Engine, EngineState};

struct ArchiveDownload<'a> {
    control: download::DownloadControl,
    events: &'a std::sync::Arc<dyn crate::core::Events>,
    finished: bool,
}
impl Drop for ArchiveDownload<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.control.request_cancel();
            self.events.emit("rebost://download", serde_json::json!({
                "kind": "engine", "id": "engine", "name": "AI engine", "done": true, "error": "cancelled"
            }));
        }
    }
}

impl Engine {
    fn engine_binary(&self, pin: &EnginePin) -> PathBuf {
        self.ctx
            .paths
            .engine_dir()
            .join(extract_dir_name(pin))
            .join(llama_server_file_name())
    }

    fn pin_is_ready(&self, pin: &EnginePin) -> bool {
        let binary = self.engine_binary(pin);
        if !binary.exists() {
            return false;
        }
        match runtime_for(pin) {
            Some(runtime) => binary
                .parent()
                .map(|dir| dir.join(runtime.sidecar).is_file())
                .unwrap_or(false),
            None => true,
        }
    }

    /// Preferred GPU build when the hardware is there; otherwise the installer pin.
    /// Callers fall back to the bundled pin if this download or spawn fails.
    pub async fn ensure_binary(&self) -> Result<(PathBuf, &'static EnginePin)> {
        let bundled = current_engine_pin()?;
        if self
            .skip_optional
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let path = self.ensure_pin_binary(bundled, true).await?;
            return Ok((path, bundled));
        }
        let preferred = preferred_engine_pin()?;
        if !std::ptr::eq(preferred, bundled) {
            match self.ensure_pin_binary(preferred, false).await {
                Ok(path) => return Ok((path, preferred)),
                Err(error) => {
                    self.skip_optional
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    self.record_fallback(format!("{}: {error}", preferred.accelerator));
                    log::warn!(
                        "optional {} engine unavailable ({error:#}); using bundled {}",
                        preferred.accelerator,
                        bundled.accelerator
                    );
                }
            }
        }
        let path = self.ensure_pin_binary(bundled, true).await?;
        Ok((path, bundled))
    }

    /// Start on the CPU build when it already had to replace the GPU build
    /// for this AI; otherwise the usual preference.
    pub(super) async fn ensure_start_binary(
        &self,
        cpu: Option<&'static EnginePin>,
    ) -> Result<(PathBuf, &'static EnginePin)> {
        if let Some(cpu) = cpu {
            match self.ensure_pin_binary(cpu, false).await {
                Ok(path) => return Ok((path, cpu)),
                Err(error) => {
                    log::warn!("CPU engine unavailable ({error:#}); trying the usual build")
                }
            }
        }
        self.ensure_binary().await
    }

    /// Make sure one llama.cpp build is present. Preference: already extracted,
    /// `REBOST_ENGINE_ARCHIVE` (bundled pin only), the installer's copy of this
    /// archive, then GitHub.
    pub(super) async fn ensure_pin_binary(
        &self,
        pin: &'static EnginePin,
        allow_local: bool,
    ) -> Result<PathBuf> {
        if self.pin_is_ready(pin) {
            return Ok(self.engine_binary(pin));
        }
        self.set_status(EngineState::Starting, Some("Preparing the AI…".into()));
        let engine_dir = self.ctx.paths.engine_dir();
        std::fs::create_dir_all(&engine_dir)?;
        let target = engine_dir.join(extract_dir_name(pin));

        if !self.engine_binary(pin).exists() {
            self.unpack_server_archive(pin, allow_local, &engine_dir, &target)
                .await?;
        }
        if let Some(runtime) = runtime_for(pin) {
            if !self.pin_is_ready(pin) {
                self.unpack_runtime(runtime, &engine_dir, &target).await?;
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if target.is_dir() {
                for entry in std::fs::read_dir(&target)?.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        let _ =
                            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
                    }
                }
            }
        }

        let binary = self.engine_binary(pin);
        if !self.pin_is_ready(pin) {
            return Err(anyhow!("engine archive did not contain llama-server"));
        }
        log::info!(
            "AI engine {ENGINE_RELEASE} {} is ready",
            pin.accelerator.to_ascii_lowercase()
        );
        Ok(binary)
    }

    async fn unpack_server_archive(
        &self,
        pin: &EnginePin,
        allow_local: bool,
        engine_dir: &Path,
        target: &Path,
    ) -> Result<()> {
        let download_dest = engine_dir.join(pin.file_name);
        // `REBOST_ENGINE_ARCHIVE` stands in for the bundled pin only. An
        // optional build is used from the installer when it ships one (the
        // Flatpak carries its CPU build), and downloaded otherwise.
        let env_archive =
            std::env::var_os("REBOST_ENGINE_ARCHIVE").filter(|p| !p.is_empty() && allow_local);
        let bundled = self.ctx.paths.bundled_engine_archive(pin.file_name);

        let (archive, verify_pin_sha, delete_after_unpack) =
            if let Some(local) = resolve_local_archive(env_archive, bundled.as_deref()) {
                log::info!(
                    "unpacking AI engine {ENGINE_RELEASE} {} from {}",
                    pin.accelerator.to_ascii_lowercase(),
                    local.path.display()
                );
                (local.path, local.verify_pin_sha, local.delete_after_unpack)
            } else {
                anyhow::ensure!(
                    super::pin::can_download_archive(pin.os, pin.url),
                    "Windows engine is missing from the installation"
                );
                if allow_local {
                    log::info!("downloading AI engine {ENGINE_RELEASE} ({})", pin.file_name);
                } else {
                    log::info!(
                        "downloading optional {} engine {ENGINE_RELEASE} ({})",
                        pin.accelerator,
                        pin.file_name
                    );
                }
                self.download_archive(pin.url, &download_dest, pin.sha256, "AI engine")
                    .await?;
                (download_dest, false, true)
            };

        if verify_pin_sha {
            download::verify_sha256_blocking(&archive, pin.sha256)
                .context("engine archive SHA-256")?;
        }

        let extract_dir = engine_dir.join(format!(
            "extract-tmp-{}",
            pin.accelerator.to_ascii_lowercase()
        ));
        let _ = std::fs::remove_dir_all(&extract_dir);
        std::fs::create_dir_all(&extract_dir)?;
        unpack_engine_archive(&archive, &extract_dir)?;
        let found = super::process::find_llama_server(&extract_dir)
            .ok_or_else(|| anyhow!("engine archive did not contain llama-server"))?;
        let home = found
            .parent()
            .ok_or_else(|| anyhow!("engine binary has no parent directory"))?;
        let _ = std::fs::remove_dir_all(target);
        if home == extract_dir.as_path() {
            std::fs::rename(&extract_dir, target)?;
        } else {
            std::fs::rename(home, target)?;
            let _ = std::fs::remove_dir_all(&extract_dir);
        }
        if delete_after_unpack {
            let _ = std::fs::remove_file(&archive);
        }
        Ok(())
    }

    async fn unpack_runtime(
        &self,
        runtime: &super::pin::EngineRuntimePin,
        engine_dir: &Path,
        target: &Path,
    ) -> Result<()> {
        let bundled = self
            .ctx
            .paths
            .bundled_engine_archive(runtime.file_name)
            .filter(|p| p.is_file());
        let downloaded = bundled.is_none();
        let dest = if let Some(path) = bundled {
            path
        } else {
            anyhow::ensure!(
                super::pin::can_download_archive(runtime.os, runtime.url),
                "Windows CUDA runtime is missing from the installation"
            );
            let dest = engine_dir.join(runtime.file_name);
            log::info!("downloading CUDA runtime ({})", runtime.file_name);
            self.download_archive(runtime.url, &dest, runtime.sha256, "AI engine")
                .await?;
            dest
        };
        let extract_dir = engine_dir.join("extract-tmp-runtime");
        let _ = std::fs::remove_dir_all(&extract_dir);
        std::fs::create_dir_all(&extract_dir)?;
        unpack_engine_archive(&dest, &extract_dir)?;
        std::fs::create_dir_all(target)?;
        // Linux puts the three shared libraries in a directory named after the archive.
        let source = match runtime.file_name.strip_suffix(".tar.gz") {
            Some(directory) => extract_dir.join(directory),
            None => extract_dir.clone(),
        };
        install_runtime_files(&source, target, runtime.sidecar)?;
        let _ = std::fs::remove_dir_all(&extract_dir);
        if downloaded {
            let _ = std::fs::remove_file(&dest);
        }
        if !target.join(runtime.sidecar).is_file() {
            return Err(anyhow!(
                "CUDA runtime archive did not contain {}",
                runtime.sidecar
            ));
        }
        Ok(())
    }

    async fn download_archive(
        &self,
        url: &str,
        dest: &Path,
        sha256: &str,
        name: &str,
    ) -> Result<()> {
        let mut transfer = ArchiveDownload {
            control: download::DownloadControl::new(),
            events: &self.ctx.events,
            finished: false,
        };
        let result = download::download(
            &self.download_client,
            url,
            dest,
            &download::DownloadTicket {
                kind: "engine",
                id: "engine".into(),
                name: name.into(),
            },
            Some(sha256),
            None,
            &self.ctx.events.clone(),
            &transfer.control,
        )
        .await;
        transfer.finished = true;
        result
    }
}

/// Delete builds an earlier release unpacked and folders an interrupted
/// unpack left. Everything else in the engine folder stays, OCR packs included.
pub(super) fn remove_old_builds(engine_dir: &Path) {
    let current: Vec<String> = ENGINE_PINS
        .iter()
        .chain(ENGINE_OPTIONAL_PINS)
        .map(extract_dir_name)
        .collect();
    let Ok(entries) = std::fs::read_dir(engine_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let old = entry.file_type().is_ok_and(|kind| kind.is_dir())
            && !current.contains(&name)
            && (name.starts_with("extract-tmp-")
                || super::process::find_llama_server(&path).is_some());
        if !old {
            continue;
        }
        match std::fs::remove_dir_all(&path) {
            Ok(()) => log::info!("removed old AI engine folder {name}"),
            Err(error) => log::warn!("could not remove old AI engine folder {name}: {error}"),
        }
    }
}

/// Publish the readiness sidecar last so an interrupted install is retried.
fn install_runtime_files(source: &Path, target: &Path, sidecar: &str) -> Result<()> {
    let source = source.canonicalize()?;
    let marker = source.join(sidecar);
    anyhow::ensure!(marker.is_file(), "runtime is missing {sidecar}");
    // Copy from the intact archive tree. A SONAME can refer to a sibling that
    // appears later, and a retry may have to replace a partially copied DLL.
    let pending = target.join(format!("{sidecar}.installing"));
    for entry in std::fs::read_dir(&source)? {
        let entry = entry?;
        let file = entry.path().canonicalize()?;
        anyhow::ensure!(
            file.parent() == Some(source.as_path()) && file.is_file(),
            "unexpected entry in CUDA runtime: {}",
            entry.path().display()
        );
        let output = if entry.file_name() == std::ffi::OsStr::new(sidecar) {
            pending.clone()
        } else {
            target.join(entry.file_name())
        };
        std::fs::copy(file, output)?;
    }
    std::fs::rename(pending, target.join(sidecar))?;
    Ok(())
}

/// Local archive to unpack: env override, then the installer bundle.
/// GitHub is only the fallback when neither is present. Never copies the
/// bundle into app data — unpack from the source path.
struct LocalArchive {
    path: PathBuf,
    verify_pin_sha: bool,
    delete_after_unpack: bool,
}

fn resolve_local_archive(
    env_archive: Option<std::ffi::OsString>,
    bundled: Option<&Path>,
) -> Option<LocalArchive> {
    if let Some(path) = env_archive.filter(|p| !p.is_empty()) {
        return Some(LocalArchive {
            path: PathBuf::from(path),
            verify_pin_sha: true,
            delete_after_unpack: false,
        });
    }
    bundled
        .filter(|path| path.is_file())
        .map(|path| LocalArchive {
            path: path.to_path_buf(),
            // Signed releases re-sign the binaries inside this archive (Mach-O
            // for notary, Authenticode on Windows), so the bytes no longer
            // match the GitHub pin SHA.
            verify_pin_sha: false,
            delete_after_unpack: false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Release CI calls this on native x64 and ARM64. No bundled resource or GPU
    // is needed: exercise the real downloader and the Windows loader on a clean profile.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "downloads the signed Windows CUDA engine and runtime"]
    async fn windows_cuda_download_and_launch() -> Result<()> {
        let profile = tempfile::tempdir()?;
        let ctx = crate::core::Ctx::new(
            crate::paths::Paths::new(profile.path()),
            std::sync::Arc::new(crate::core::NoopEvents),
            crate::ingest::extract::ExtractorSettings::default(),
        )?;
        let engine = Engine::new(ctx);
        let pin =
            super::super::pin::optional_pin_for("windows", std::env::consts::ARCH, "CUDA").unwrap();
        let binary = engine.ensure_pin_binary(pin, false).await?;
        let dir = binary.parent().unwrap();
        assert!(dir.join("llama-common.dll").is_file());
        let signatures = std::process::Command::new("pwsh.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                r#"$ErrorActionPreference='Stop'; Get-ChildItem -File -Recurse | Where-Object { $_.Extension -in '.dll','.exe' } | ForEach-Object { $s = Get-AuthenticodeSignature -LiteralPath $_.FullName; if ($s.Status -ne 'Valid') { throw ($_.Name + [string]$s.Status) } }"#])
            .current_dir(dir).status()?;
        assert!(
            signatures.success(),
            "invalid publisher on a downloaded binary"
        );
        let version = std::process::Command::new(&binary)
            .arg("--version")
            .current_dir(dir)
            .output()?;
        assert!(version.status.success(), "{version:?}");
        assert_eq!(engine.ensure_pin_binary(pin, false).await?, binary);
        Ok(())
    }

    #[test]
    fn env_archive_wins_over_bundle() {
        let bundled = PathBuf::from("/bundle/engine.tar.gz");
        let found = resolve_local_archive(
            Some(std::ffi::OsString::from("/tmp/test-engine.tar.gz")),
            Some(&bundled),
        )
        .unwrap();
        assert_eq!(found.path, PathBuf::from("/tmp/test-engine.tar.gz"));
        assert!(found.verify_pin_sha);
        assert!(!found.delete_after_unpack);
    }

    #[test]
    fn bundle_is_unpacked_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("engine.tar.gz");
        std::fs::write(&archive, b"x").unwrap();
        let found = resolve_local_archive(None, Some(&archive)).unwrap();
        assert_eq!(found.path, archive);
        assert!(!found.verify_pin_sha);
        assert!(!found.delete_after_unpack);
        assert!(resolve_local_archive(None, None).is_none());
        assert!(resolve_local_archive(Some(std::ffi::OsString::new()), Some(&archive)).is_some());
    }

    #[test]
    fn only_old_builds_and_unpack_leftovers_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let engine = dir.path();
        let current = extract_dir_name(current_engine_pin().unwrap());
        for build in [current.as_str(), "1.1.1-metal", "b5000"] {
            let bin = engine.join(build).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join(llama_server_file_name()), b"x").unwrap();
        }
        std::fs::create_dir_all(engine.join("extract-tmp-cpu")).unwrap();
        std::fs::create_dir_all(engine.join("tessdata")).unwrap();
        std::fs::write(engine.join("tessdata").join("eng.traineddata"), b"x").unwrap();
        std::fs::write(engine.join("llama-server.pid"), b"1").unwrap();
        remove_old_builds(engine);
        let mut left: Vec<String> = std::fs::read_dir(engine)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let mut expected = vec![current, "llama-server.pid".into(), "tessdata".into()];
        expected.sort();
        assert_eq!(left, expected);
    }

    #[test]
    fn pin_file_name_is_stable() {
        let pin = current_engine_pin().unwrap();
        assert!(!pin.file_name.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn install_runtime_resolves_sonames_beside_the_server() {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("libcudart.so.13.5"), b"runtime").unwrap();
        std::os::unix::fs::symlink("libcudart.so.13.5", src.path().join("libcudart.so.13"))
            .unwrap();
        std::fs::write(src.path().join("libcublas.so.13.5"), b"blas").unwrap();
        std::os::unix::fs::symlink("libcublas.so.13.5", src.path().join("libcublas.so.13"))
            .unwrap();
        install_runtime_files(src.path(), dest.path(), "libcudart.so.13").unwrap();
        assert_eq!(
            std::fs::read(dest.path().join("libcudart.so.13")).unwrap(),
            b"runtime"
        );
        assert_eq!(
            std::fs::read(dest.path().join("libcublas.so.13")).unwrap(),
            b"blas"
        );
    }

    #[test]
    fn install_runtime_files_merges_sidecars() {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("cudart64_12.dll"), b"rt").unwrap();
        std::fs::write(dest.path().join("llama-server"), b"bin").unwrap();
        std::fs::write(src.path().join("cublas64_12.dll"), b"blas").unwrap();
        std::fs::write(dest.path().join("cublas64_12.dll"), b"incomplete").unwrap();
        install_runtime_files(src.path(), dest.path(), "cudart64_12.dll").unwrap();
        assert_eq!(
            std::fs::read(dest.path().join("cublas64_12.dll")).unwrap(),
            b"blas"
        );
        assert_eq!(
            std::fs::read(dest.path().join("cudart64_12.dll")).unwrap(),
            b"rt"
        );
        assert_eq!(
            std::fs::read(dest.path().join("llama-server")).unwrap(),
            b"bin"
        );
    }
}
