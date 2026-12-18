//! Pinned llama.cpp archives per OS and architecture.
//!
//! Contributors should not need a llama.cpp toolchain. Rebost follows
//! official `v*` releases, not nightlies. Those tags do not attach OS
//! archives; the binaries live on the nightly tag named in that release.
//! Bumping the engine means updating `ENGINE_RELEASE`, `ENGINE_BUILD`,
//! every row in `ENGINE_PINS`, and the optional GPU rows when those
//! archives move.
//!
//! macOS has an Apple Silicon pin only: llama.cpp stopped publishing a
//! macOS x64 archive after 1.1.1, so Rebost 1.5.2 is the last version for
//! Intel Macs.

use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};

/// Official llama.cpp semver. Bump only when they cut a new `v*` release.
pub const ENGINE_RELEASE: &str = "1.2.0";
/// GitHub tag that hosts the archives for [`ENGINE_RELEASE`].
pub const ENGINE_BUILD: &str = "b13368";
/// Authenticode-signed copies of the Windows CUDA archives for [`ENGINE_BUILD`]
/// (`release-windows.yml` with `cuda_build`), on their own prerelease.
pub const SIGNED_WINDOWS_ARCHIVES: &str =
    "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b13368/";

pub fn can_download_archive(os: &str, url: &str) -> bool {
    os != "windows" || url.starts_with(SIGNED_WINDOWS_ARCHIVES)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnginePin {
    pub os: &'static str,
    pub arch: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub file_name: &'static str,
    /// What llama.cpp will use on this build: Metal, Vulkan, CUDA, OpenCL, or CPU.
    pub accelerator: &'static str,
}

/// CUDA runtime downloaded on first warmup and installed beside the matching server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineRuntimePin {
    pub os: &'static str,
    pub arch: &'static str,
    pub accelerator: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub file_name: &'static str,
    /// File that must sit next to `llama-server` before this pin is ready.
    pub sidecar: &'static str,
}

/// Host-selected pin. CI HEAD-checks every `url`.
pub const ENGINE_PINS: &[EnginePin] = &[
    EnginePin {
        os: "macos",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-macos-arm64.tar.gz",
        sha256: "615d610946ca893197d29d6fe4fced29db4a65aafc06c6883617902cdf8b066c",
        file_name: "llama-b13368-bin-macos-arm64.tar.gz",
        accelerator: "Metal",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-vulkan-x64.zip",
        sha256: "77549767d85ad0fa04d8c5823394baad7b24ee032e2f444b065c65d51e125a07",
        file_name: "llama-b13368-bin-win-vulkan-x64.zip",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-cpu-arm64.zip",
        sha256: "657c75770f99e64ad1be8714244af0889e68fa77cb12fc080867e497286c7598",
        file_name: "llama-b13368-bin-win-cpu-arm64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-vulkan-x64.tar.gz",
        sha256: "cf3808175fe69d93f2b5283a9585638603cb61a7b4e6bb7e03fc2f8994ebddd5",
        file_name: "llama-b13368-bin-ubuntu-vulkan-x64.tar.gz",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-vulkan-arm64.tar.gz",
        sha256: "fc115b1915440b027e787cbeb323afca71c79f461ac3e264f0df744b0c4f31be",
        file_name: "llama-b13368-bin-ubuntu-vulkan-arm64.tar.gz",
        accelerator: "Vulkan",
    },
];

/// Optional CUDA and Adreno OpenCL builds downloaded for matching hardware.
/// The CPU builds (~15-26 MiB) are the last resort when the bundled Vulkan
/// build will not start on a computer's graphics driver.
pub const ENGINE_OPTIONAL_PINS: &[EnginePin] = &[
    EnginePin {
        os: "windows",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b13368/llama-b13368-bin-win-cuda-13.5-arm64.zip",
        sha256: "b361e6ccc8c9228e006215724e09b0749b8e3e0e58b84af874aa117d18cb343c",
        file_name: "llama-b13368-bin-win-cuda-13.5-arm64.zip",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "0fbf1afb636afa30ec80a8b9c2befd03c2a1e73d4fa9ebd3778fa2d69ff2242e",
        file_name: "llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-cpu-x64.zip",
        sha256: "6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f",
        file_name: "llama-b13368-bin-win-cpu-x64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b13368/llama-b13368-bin-win-cuda-12.4-x64.zip",
        sha256: "d15356e1961c74916254281853d93836da60d5fedbd75615065f571c1a27555d",
        file_name: "llama-b13368-bin-win-cuda-12.4-x64.zip",
        accelerator: "CUDA",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-opencl-adreno-arm64.zip",
        sha256: "b49cd8d7382f16c5988591381cb482ed8b04e169b51ce5e25052bd036c607629",
        file_name: "llama-b13368-bin-win-opencl-adreno-arm64.zip",
        accelerator: "OpenCL",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-x64.tar.gz",
        sha256: "20bc773e5520fd593df1cd7f51d9845f4b7e565296fbda940db739727358ba83",
        file_name: "llama-b13368-bin-ubuntu-x64.tar.gz",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-arm64.tar.gz",
        sha256: "d8d87879ea308f4f3e6bfcd2ed2b913e39da20d1da890958607be6aa51494580",
        file_name: "llama-b13368-bin-ubuntu-arm64.tar.gz",
        accelerator: "CPU",
    },
];

pub const ENGINE_OPTIONAL_RUNTIMES: &[EngineRuntimePin] = &[
    EngineRuntimePin {
        os: "windows",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b13368/cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sha256: "2a377b294542a124313bd314137c01c63fcbb974694da6bd1bf03a63dba9cbbc",
        file_name: "cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sidecar: "cudart64_13.dll",
    },
    EngineRuntimePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/cudart-llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "256a0f9dd41147b7d6cee13a6f949b3d6a3500123a3b187695cec4566cb3257d",
        file_name: "cudart-llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sidecar: "libcudart.so.13",
    },
EngineRuntimePin {
    os: "windows",
    arch: "x86_64",
    accelerator: "CUDA",
    url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b13368/cudart-llama-bin-win-cuda-12.4-x64.zip",
        sha256: "95a9143ccc9efd6d40d47d99465b3dfcc2a65e0b2a36002e04cac5f56773b60c",
        file_name: "cudart-llama-bin-win-cuda-12.4-x64.zip",
    sidecar: "cudart64_12.dll",
}];

pub fn pin_for(os: &str, arch: &str) -> Result<&'static EnginePin> {
    ENGINE_PINS
        .iter()
        .find(|pin| pin.os == os && pin.arch == arch)
        .ok_or_else(|| anyhow!("Rebost has no llama.cpp build for {os}/{arch} yet"))
}

pub fn current_engine_pin() -> Result<&'static EnginePin> {
    pin_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Faster GPU archive for this machine, if one exists. Callers fall back to
/// [`current_engine_pin`] when download or spawn fails.
pub fn preferred_engine_pin() -> Result<&'static EnginePin> {
    if let Some(pin) = super::gpu::preferred_optional_pin() {
        return Ok(pin);
    }
    current_engine_pin()
}

pub fn optional_pin_for(os: &str, arch: &str, accelerator: &str) -> Option<&'static EnginePin> {
    ENGINE_OPTIONAL_PINS
        .iter()
        .find(|pin| pin.os == os && pin.arch == arch && pin.accelerator == accelerator)
}

/// CPU-only build tried after the bundled GPU build fails to start.
pub fn cpu_fallback_pin() -> Option<&'static EnginePin> {
    cpu_fallback_pin_for(std::env::consts::OS, std::env::consts::ARCH)
}

fn cpu_fallback_pin_for(os: &str, arch: &str) -> Option<&'static EnginePin> {
    let bundled = pin_for(os, arch).ok()?;
    if bundled.accelerator == "CPU" {
        return None;
    }
    optional_pin_for(os, arch, "CPU")
}

pub fn runtime_for(pin: &EnginePin) -> Option<&'static EngineRuntimePin> {
    ENGINE_OPTIONAL_RUNTIMES.iter().find(|runtime| {
        runtime.os == pin.os && runtime.arch == pin.arch && runtime.accelerator == pin.accelerator
    })
}

pub fn extract_dir_name(pin: &EnginePin) -> String {
    let name = format!(
        "{}-{}",
        ENGINE_RELEASE,
        pin.accelerator.to_ascii_lowercase()
    );
    if pin.os == "windows" {
        return format!("{name}-{}-signed-v1", pin.arch);
    }
    name
}

/// Map a Rust/Tauri target triple onto a pin (one installer per triple).
#[cfg(test)]
fn pin_for_target_triple(triple: &str) -> Result<&'static EnginePin> {
    let (os, arch) = match triple {
        "aarch64-apple-darwin" => ("macos", "aarch64"),
        "x86_64-pc-windows-msvc" => ("windows", "x86_64"),
        "aarch64-pc-windows-msvc" => ("windows", "aarch64"),
        "x86_64-unknown-linux-gnu" => ("linux", "x86_64"),
        "aarch64-unknown-linux-gnu" => ("linux", "aarch64"),
        other => {
            return Err(anyhow!(
                "Rebost has no llama.cpp build for target {other} yet"
            ));
        }
    };
    pin_for(os, arch)
}

pub fn find_bundled_engine_archive(
    roots: impl IntoIterator<Item = impl AsRef<Path>>,
    file_name: &str,
) -> Option<PathBuf> {
    roots.into_iter().find_map(|root| {
        let path = root.as_ref().join(file_name);
        path.is_file().then_some(path)
    })
}

pub fn llama_server_file_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// The GPU shares system memory: Apple Silicon, and NVIDIA on Windows on Arm
/// (RTX Spark N1X), where Windows reports only a small dedicated carve-out.
/// Linux aarch64 CUDA is left out: it can be a discrete card on an Arm server.
pub fn unified_memory(pin: &EnginePin) -> bool {
    pin.accelerator == "Metal"
        || (pin.accelerator == "CUDA" && pin.os == "windows" && pin.arch == "aarch64")
}

/// Discrete NVIDIA/AMD/Intel GPUs copy weights off mmap into RAM before
/// upload. Metal, Adreno, and CPU keep mmap (unified or page-cache).
pub fn no_mmap_for(pin: &EnginePin) -> bool {
    matches!(pin.accelerator, "Vulkan" | "CUDA")
}

pub fn is_llama_server_file_name(name: Option<&std::ffi::OsStr>) -> bool {
    matches!(
        name.and_then(|n| n.to_str()),
        Some("llama-server" | "llama-server.exe")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_memory_is_metal_and_windows_arm_cuda() {
        let mac = pin_for("macos", "aarch64").unwrap();
        assert!(unified_memory(mac));
        let n1x = optional_pin_for("windows", "aarch64", "CUDA").unwrap();
        assert!(unified_memory(n1x));
        let rtx = optional_pin_for("windows", "x86_64", "CUDA").unwrap();
        assert!(!unified_memory(rtx));
        let arm_server = optional_pin_for("linux", "aarch64", "CUDA").unwrap();
        assert!(!unified_memory(arm_server));
    }

    fn archive_prefix() -> String {
        format!("https://github.com/ggml-org/llama.cpp/releases/download/{ENGINE_BUILD}/")
    }

    #[test]
    fn host_has_a_pin() {
        current_engine_pin().unwrap();
    }

    #[test]
    fn official_release_uses_named_nightly_archives() {
        assert_eq!(ENGINE_RELEASE, "1.2.0");
        assert_eq!(ENGINE_BUILD, "b13368");
    }

    #[test]
    fn pins_are_unique_and_well_formed() {
        let prefix = archive_prefix();
        let mut seen = std::collections::HashSet::new();
        for pin in ENGINE_PINS.iter().chain(ENGINE_OPTIONAL_PINS.iter()) {
            assert!(
                pin.url
                    .starts_with(if pin.os == "windows" && pin.accelerator == "CUDA" {
                        SIGNED_WINDOWS_ARCHIVES
                    } else {
                        &prefix
                    }),
                "{} is not under the {ENGINE_BUILD} archives for {ENGINE_RELEASE}",
                pin.url
            );
            assert!(
                pin.url.ends_with(pin.file_name),
                "{} does not end with {}",
                pin.url,
                pin.file_name
            );
            assert_eq!(pin.sha256.len(), 64, "{}", pin.file_name);
            assert!(
                pin.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                pin.file_name
            );
            assert!(
                seen.insert((pin.os, pin.arch, pin.accelerator)),
                "duplicate pin for {}/{}/{}",
                pin.os,
                pin.arch,
                pin.accelerator
            );
        }
        let mut bundled = std::collections::HashSet::new();
        for pin in ENGINE_PINS {
            assert!(
                bundled.insert((pin.os, pin.arch)),
                "two bundled pins for {}/{}",
                pin.os,
                pin.arch
            );
        }
        for runtime in ENGINE_OPTIONAL_RUNTIMES {
            assert!(
                runtime.url.starts_with(if runtime.os == "windows" {
                    SIGNED_WINDOWS_ARCHIVES
                } else {
                    &prefix
                }),
                "{}",
                runtime.url
            );
            assert!(runtime.url.ends_with(runtime.file_name), "{}", runtime.url);
            assert_eq!(runtime.sha256.len(), 64, "{}", runtime.file_name);
            assert!(
                runtime.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                runtime.file_name
            );
            assert!(
                optional_pin_for(runtime.os, runtime.arch, runtime.accelerator).is_some(),
                "runtime {} has no matching optional pin",
                runtime.file_name
            );
        }
    }

    #[test]
    fn target_triples_match_desktop_pins() {
        assert_eq!(
            pin_for_target_triple("aarch64-apple-darwin")
                .unwrap()
                .file_name,
            "llama-b13368-bin-macos-arm64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b13368-bin-win-vulkan-x64.zip"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b13368-bin-win-cpu-arm64.zip"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b13368-bin-ubuntu-vulkan-x64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b13368-bin-ubuntu-vulkan-arm64.tar.gz"
        );
        assert!(pin_for_target_triple("wasm32-unknown-unknown").is_err());
    }

    #[test]
    fn find_bundled_archive_picks_named_file() {
        let dir = tempfile::tempdir().unwrap();
        let name = "llama-fake.tar.gz";
        std::fs::write(dir.path().join(name), b"x").unwrap();
        let found = find_bundled_engine_archive([dir.path()], name).unwrap();
        assert_eq!(found.file_name().unwrap(), name);
        assert!(find_bundled_engine_archive([dir.path()], "missing.bin").is_none());
    }

    #[test]
    fn no_mmap_is_discrete_gpu_only() {
        let vulkan = pin_for("windows", "x86_64").unwrap();
        let cuda = optional_pin_for("windows", "x86_64", "CUDA").unwrap();
        let metal = pin_for("macos", "aarch64").unwrap();
        let cpu = pin_for("windows", "aarch64").unwrap();
        let opencl = optional_pin_for("windows", "aarch64", "OpenCL").unwrap();
        assert!(no_mmap_for(vulkan));
        assert!(no_mmap_for(cuda));
        assert!(!no_mmap_for(metal));
        assert!(!no_mmap_for(cpu));
        assert!(!no_mmap_for(opencl));
    }

    #[test]
    fn cuda_pin_has_a_runtime_sidecar() {
        let cuda = optional_pin_for("windows", "x86_64", "CUDA").unwrap();
        let runtime = runtime_for(cuda).unwrap();
        assert_eq!(runtime.sidecar, "cudart64_12.dll");
        assert_eq!(runtime.sha256.len(), 64);
        assert!(runtime.file_name.contains("cudart"));
        for (os, sidecar) in [("windows", "cudart64_13.dll"), ("linux", "libcudart.so.13")] {
            let cuda = optional_pin_for(os, "aarch64", "CUDA").unwrap();
            assert_eq!(runtime_for(cuda).unwrap().sidecar, sidecar);
        }
        assert!(runtime_for(pin_for("windows", "x86_64").unwrap()).is_none());
        assert!(runtime_for(optional_pin_for("windows", "aarch64", "OpenCL").unwrap()).is_none());
    }

    #[test]
    fn extract_dir_is_release_plus_accelerator() {
        assert_eq!(
            extract_dir_name(pin_for("macos", "aarch64").unwrap()),
            "1.2.0-metal"
        );
        for arch in ["x86_64", "aarch64"] {
            let cuda = optional_pin_for("windows", arch, "CUDA").unwrap();
            assert_eq!(
                extract_dir_name(cuda),
                format!("1.2.0-cuda-{arch}-signed-v1")
            );
        }
    }

    #[test]
    fn only_a_gpu_bundle_has_a_cpu_fallback() {
        let fallback = cpu_fallback_pin_for("windows", "x86_64").unwrap();
        assert_eq!(fallback.accelerator, "CPU");
        assert_eq!(fallback.file_name, "llama-b13368-bin-win-cpu-x64.zip");
        assert!(cpu_fallback_pin_for("windows", "aarch64").is_none());
        assert!(cpu_fallback_pin_for("macos", "aarch64").is_none());
        for (arch, file_name) in [
            ("x86_64", "llama-b13368-bin-ubuntu-x64.tar.gz"),
            ("aarch64", "llama-b13368-bin-ubuntu-arm64.tar.gz"),
        ] {
            let fallback = cpu_fallback_pin_for("linux", arch).unwrap();
            assert_eq!(fallback.accelerator, "CPU");
            assert_eq!(fallback.file_name, file_name);
        }
    }
}
