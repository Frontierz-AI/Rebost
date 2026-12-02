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
pub const ENGINE_RELEASE: &str = "1.1.0";
/// GitHub tag that hosts the archives for [`ENGINE_RELEASE`].
pub const ENGINE_BUILD: &str = "b12774";
/// Authenticode-signed copies of the Windows CUDA archives for [`ENGINE_BUILD`]
/// (`release-windows.yml` with `cuda_build`), on their own prerelease.
pub const SIGNED_WINDOWS_ARCHIVES: &str =
    "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12774/";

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
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-macos-arm64.tar.gz",
        sha256: "70311c4751ed3221e63f47769327dd088d7400f76dcfb81c66ec843db165814d",
        file_name: "llama-b12774-bin-macos-arm64.tar.gz",
        accelerator: "Metal",
    },
    EnginePin {
        os: "macos",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-macos-x64.tar.gz",
        sha256: "0368e3dbdae70065a928c130aa235efc84090bb7817c3267998f00df4e6ed862",
        file_name: "llama-b12774-bin-macos-x64.tar.gz",
        accelerator: "Metal",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-vulkan-x64.zip",
        sha256: "d29a16265d26ef7598209caaf1a544cbfa6abe2858c24b0ce4ae6bff87a76f22",
        file_name: "llama-b12774-bin-win-vulkan-x64.zip",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-cpu-arm64.zip",
        sha256: "0ba8524390eee562ce196a5a901ea26cc4af1ea539b932fef0e91f4a5f7c8b3c",
        file_name: "llama-b12774-bin-win-cpu-arm64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-vulkan-x64.tar.gz",
        sha256: "75b7044df1232bd5bc78ffc753f14a5a44d9f3b5c67228b6103705c57084d02d",
        file_name: "llama-b12774-bin-ubuntu-vulkan-x64.tar.gz",
        accelerator: "Vulkan",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-vulkan-arm64.tar.gz",
        sha256: "e5023727501802ee7692396cf2a018790bb2f0acf989d8c8964bb44ea2b25c7b",
        file_name: "llama-b12774-bin-ubuntu-vulkan-arm64.tar.gz",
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
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12774/llama-b12774-bin-win-cuda-13.5-arm64.zip",
        sha256: "e395a7c102c5b3a3af3a8099a6503f5bb2236b1783e89940d260f7b73522bc08",
        file_name: "llama-b12774-bin-win-cuda-13.5-arm64.zip",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "3f654b5d2043a6706af30a506fe732dd8a13e01dcb006a0ba54bf767df7fcca9",
        file_name: "llama-b12774-bin-ubuntu-cuda-13.5-arm64.tar.gz",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-cpu-x64.zip",
        sha256: "44b70b20f3374eec3d16a002beceefef33cc3565678caeb3eea5f6cacba61836",
        file_name: "llama-b12774-bin-win-cpu-x64.zip",
        accelerator: "CPU",
    },
    EnginePin {
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12774/llama-b12774-bin-win-cuda-12.4-x64.zip",
        sha256: "762dab6f376a2e9c600c5ce4a7a9566b620519c2458ea9b8a882f14b13f5b39d",
        file_name: "llama-b12774-bin-win-cuda-12.4-x64.zip",
        accelerator: "CUDA",
    },
    EnginePin {
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-opencl-adreno-arm64.zip",
        sha256: "af7a4cb04682c5cb9991bb7974eb68fad78dea4ae97447bbf01048963f8568c6",
        file_name: "llama-b12774-bin-win-opencl-adreno-arm64.zip",
        accelerator: "OpenCL",
    },
    EnginePin {
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-x64.tar.gz",
        sha256: "ab5837cca2317cfb7ecb5f85b550934e7355cd9df74cdde6e106581457034dbb",
        file_name: "llama-b12774-bin-ubuntu-x64.tar.gz",
        accelerator: "CPU",
    },
    EnginePin {
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-arm64.tar.gz",
        sha256: "068e15b27cfaf2733855c313baad26fbce84952cbb770500e806073c41aa4214",
        file_name: "llama-b12774-bin-ubuntu-arm64.tar.gz",
        accelerator: "CPU",
    },
];

pub const ENGINE_OPTIONAL_RUNTIMES: &[EngineRuntimePin] = &[
    EngineRuntimePin {
        os: "windows",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12774/cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sha256: "2a377b294542a124313bd314137c01c63fcbb974694da6bd1bf03a63dba9cbbc",
        file_name: "cudart-llama-bin-win-cuda-13.5-arm64.zip",
        sidecar: "cudart64_13.dll",
    },
    EngineRuntimePin {
        os: "linux",
        arch: "aarch64",
        accelerator: "CUDA",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12774/cudart-llama-b12774-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sha256: "1037bcd9fafa31d1d348cba306af4150da2fdb642fe2535c776a1e89bfac744e",
        file_name: "cudart-llama-b12774-bin-ubuntu-cuda-13.5-arm64.tar.gz",
        sidecar: "libcudart.so.13",
    },
EngineRuntimePin {
    os: "windows",
    arch: "x86_64",
    accelerator: "CUDA",
    url: "https://github.com/Frontierz-AI/Rebost/releases/download/engine-b12774/cudart-llama-bin-win-cuda-12.4-x64.zip",
        sha256: "81518a49702a6075d8bb74042eb98b1d9c48523faaf86ad72446bab1a41f5f7d",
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
        assert_eq!(ENGINE_RELEASE, "1.1.0");
        assert_eq!(ENGINE_BUILD, "b12774");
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
            "llama-b12774-bin-macos-arm64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-apple-darwin")
                .unwrap()
                .file_name,
            "llama-b12774-bin-macos-x64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b12774-bin-win-vulkan-x64.zip"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-pc-windows-msvc")
                .unwrap()
                .file_name,
            "llama-b12774-bin-win-cpu-arm64.zip"
        );
        assert_eq!(
            pin_for_target_triple("x86_64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b12774-bin-ubuntu-vulkan-x64.tar.gz"
        );
        assert_eq!(
            pin_for_target_triple("aarch64-unknown-linux-gnu")
                .unwrap()
                .file_name,
            "llama-b12774-bin-ubuntu-vulkan-arm64.tar.gz"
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
            "1.1.0-metal"
        );
        for arch in ["x86_64", "aarch64"] {
            let cuda = optional_pin_for("windows", arch, "CUDA").unwrap();
            assert_eq!(
                extract_dir_name(cuda),
                format!("1.1.0-cuda-{arch}-signed-v1")
            );
        }
    }

    #[test]
    fn only_a_gpu_bundle_has_a_cpu_fallback() {
        let fallback = cpu_fallback_pin_for("windows", "x86_64").unwrap();
        assert_eq!(fallback.accelerator, "CPU");
        assert_eq!(fallback.file_name, "llama-b12774-bin-win-cpu-x64.zip");
        assert!(cpu_fallback_pin_for("windows", "aarch64").is_none());
        assert!(cpu_fallback_pin_for("macos", "aarch64").is_none());
        for (arch, file_name) in [
            ("x86_64", "llama-b12774-bin-ubuntu-x64.tar.gz"),
            ("aarch64", "llama-b12774-bin-ubuntu-arm64.tar.gz"),
        ] {
            let fallback = cpu_fallback_pin_for("linux", arch).unwrap();
            assert_eq!(fallback.accelerator, "CPU");
            assert_eq!(fallback.file_name, file_name);
        }
    }
}
