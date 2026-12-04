//! Pinned llama.cpp archives per OS and architecture.
//!
//! Contributors should not need a llama.cpp toolchain. Rebost follows
//! official `v*` releases, not nightlies. Those tags do not attach OS
//! archives; the binaries live on the nightly tag named in that release.
//! Bumping the engine means updating `ENGINE_RELEASE`, `ENGINE_BUILD`,
//! every row in `ENGINE_PINS`, and the optional GPU rows when those
//! archives move.

use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};

/// Official llama.cpp semver. Bump only when they cut a new `v*` release.
pub const ENGINE_RELEASE: &str = "1.1.1";
/// GitHub tag that hosts the archives for [`ENGINE_RELEASE`].
pub const ENGINE_BUILD: &str = "b12977";
/// Authenticode-signed copies of the Windows CUDA archives for [`ENGINE_BUILD`]
/// (`release-windows.yml` with `cuda_build`), on their own prerelease.
pub const SIGNED_WINDOWS_ARCHIVES: &str =
    "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12977/";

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
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-macos-arm64.tar.gz",
        sha256: "3eca6041c3a4e1a42c56136c34b88c55f5dc52028b8947f3e688548de1d7b1c9",
        file_name: "llama-b12977-bin-macos-arm64.tar.gz",
        accelerator: "Metal",
    },
    EnginePin {
        os: "macos",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-macos-x64.tar.gz",
        sha256: "3c8fd1a9910907f13bb47481499222bad2ad47d23772347cb1c16663ace83a0f",
        file_name: "llama-b12977-bin-macos-x64.tar.gz",
        accelerator: "Metal",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-win-vulkan-x64.zip",
        sha256: "7eb25d19b6279242eadcd6bca45a1ffb2660b7de7fe074014ae6e2dc739c511f",
        file_name: "llama-b12977-bin-win-vulkan-x64.zip",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-win-cpu-arm64.zip",
        sha256: "623c2062368a14660c16d837c6b9c71e36981f21ed0bb80e226ac631552f0782",
        file_name: "llama-b12977-bin-win-cpu-arm64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-ubuntu-vulkan-x64.tar.gz",
        sha256: "0c594d3959fc30b3bec61f7a6a488552bc78d97f3793ebd9e96400a4c168381a",
        file_name: "llama-b12977-bin-ubuntu-vulkan-x64.tar.gz",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-ubuntu-vulkan-arm64.tar.gz",
        sha256: "de471cf4f19b56cf41e08ea224ab821977a5d04073e493719e1b37fea0148611",
        file_name: "llama-b12977-bin-ubuntu-vulkan-arm64.tar.gz",
        accelerator: "Vulkan",
    },
];

/// Optional CUDA and Adreno OpenCL builds downloaded for matching hardware.
/// The CPU builds (~13-19 MiB) are the last resort when the bundled Vulkan
/// build will not start on a computer's graphics driver.
pub const ENGINE_OPTIONAL_PINS: &[EnginePin] = &[
    EnginePin {
        os: "windows",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12977/llama-b12977-bin-win-cuda-13.5-arm64.zip",
        sha256: "c7e2f47615f8590ac90be98232af95145e1af24a7ea81623c9a2222642537b79",
        file_name: "llama-b12977-bin-win-cuda-13.5-arm64.zip",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "add44c88a3ba71f6738f7d8532786d1281a93606410e6e1cd53dd219828e0ca1",
        file_name: "llama-b12977-bin-ubuntu-cuda-13.5-arm64.tar.gz",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-win-cpu-x64.zip",
        sha256: "1c61e1b217253870cd32b1f8b066c8d9873776b30a3f26720f33468361dd78f8",
        file_name: "llama-b12977-bin-win-cpu-x64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12977/llama-b12977-bin-win-cuda-12.4-x64.zip",
        sha256: "143ff755a321f289aec7dc2bc80a84f9a18c2eb92420533db33e1097c75523f7",
        file_name: "llama-b12977-bin-win-cuda-12.4-x64.zip",
        accelerator: "CUDA",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-win-opencl-adreno-arm64.zip",
        sha256: "10087b29ce4b7ea665cc3f4e2f869c5d27cbb5f88a2969e9fd5899d4ad420257",
        file_name: "llama-b12977-bin-win-opencl-adreno-arm64.zip",
        accelerator: "OpenCL",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-ubuntu-x64.tar.gz",
        sha256: "59087e9af2e630a53bc41949c297b69a34d8c2b5aa6b60e1aa1fe11804d0a76b",
        file_name: "llama-b12977-bin-ubuntu-x64.tar.gz",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-ubuntu-arm64.tar.gz",
        sha256: "529eec8ca95e3efda5bfe0adc5d9b14ea034dfeb43d6916028f75e74aa071b8d",
        file_name: "llama-b12977-bin-ubuntu-arm64.tar.gz",
        accelerator: "CPU",
    },
];

pub const ENGINE_OPTIONAL_RUNTIMES: &[EngineRuntimePin] = &[
    EngineRuntimePin {
        os: "windows",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12977/cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sha256: "2a377b294542a124313bd314137c01c63fcbb974694da6bd1bf03a63dba9cbbc",
        file_name: "cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sidecar: "cudart64_13.dll",
    },
    EngineRuntimePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12977/cudart-llama-b12977-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "30ce779518936d77631f76c507dfe944074b3b1e3018e900c4252377e1378853",
        file_name: "cudart-llama-b12977-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sidecar: "libcudart.so.13",
    },
EngineRuntimePin {
    os: "windows",
    arch: "x86_64",
    accelerator: "CUDA",
    url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12977/cudart-llama-bin-win-cuda-12.4-x64.zip",
        sha256: "95983c8a868f6b6b3676641445dfe418b23650d99c57b3542e0ec72b4d359db8",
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
        "x86_64-apple-darwin" => ("macos", "x86_64"),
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
        assert_eq!(ENGINE_RELEASE, "1.1.1");
        assert_eq!(ENGINE_BUILD, "b12977");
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
            "llama-b12977-bin-macos-arm64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-apple-darwin")
                .unwrap()
                .file_name,
            "llama-b12977-bin-macos-x64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b12977-bin-win-vulkan-x64.zip"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b12977-bin-win-cpu-arm64.zip"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b12977-bin-ubuntu-vulkan-x64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b12977-bin-ubuntu-vulkan-arm64.tar.gz"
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
            "1.1.1-metal"
        );
        for arch in ["x86_64", "aarch64"] {
            let cuda = optional_pin_for("windows", arch, "CUDA").unwrap();
            assert_eq!(
                extract_dir_name(cuda),
                format!("1.1.1-cuda-{arch}-signed-v1")
            );
        }
    }

    #[test]
    fn only_a_gpu_bundle_has_a_cpu_fallback() {
        let fallback = cpu_fallback_pin_for("windows", "x86_64").unwrap();
        assert_eq!(fallback.accelerator, "CPU");
        assert_eq!(fallback.file_name, "llama-b12977-bin-win-cpu-x64.zip");
        assert!(cpu_fallback_pin_for("windows", "aarch64").is_none());
        assert!(cpu_fallback_pin_for("macos", "aarch64").is_none());
        for (arch, file_name) in [
            ("x86_64", "llama-b12977-bin-ubuntu-x64.tar.gz"),
            ("aarch64", "llama-b12977-bin-ubuntu-arm64.tar.gz"),
        ] {
            let fallback = cpu_fallback_pin_for("linux", arch).unwrap();
            assert_eq!(fallback.accelerator, "CPU");
            assert_eq!(fallback.file_name, file_name);
        }
    }
}
