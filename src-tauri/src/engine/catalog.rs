//! Curated model catalog and the machine-fit recommendation.

use serde::Serialize;

/// Machine profile that drives recommendation and fit labels.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineProfile {
    pub total_ram_bytes: u64,
    pub cpu: String,
    pub accelerator: String,
    pub free_disk_bytes: u64,
    pub process_arch: String,
    pub os_arch: String,
}

impl MachineProfile {
    /// `models_dir` is where AIs are downloaded: free space is measured there.
    pub fn detect(models_dir: &std::path::Path) -> Self {
        let sys = match sysinfo::System::new() {
            Ok(mut sys) => {
                sys.refresh_memory();
                sys.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
                Some(sys)
            }
            Err(err) => {
                log::warn!("could not read memory and CPU: {err}");
                None
            }
        };
        let cpu = sys
            .as_ref()
            .and_then(|sys| sys.cpus().first())
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_else(|| "Unknown CPU".to_string());
        let free_disk_bytes = crate::models_folder::free_space(models_dir).unwrap_or(0);
        let (process_arch, os_arch) = host_arch_labels();
        Self {
            total_ram_bytes: sys.as_ref().map_or(0, |sys| sys.total_memory()),
            cpu,
            accelerator: super::pin::preferred_engine_pin()
                .map(|pin| pin.accelerator.to_string())
                .unwrap_or_else(|_| "none".into()),
            free_disk_bytes,
            process_arch,
            os_arch,
        }
    }

    /// RAM the model may use: total RAM minus a reserve for the OS, Rebost,
    /// Shelves, search and OCR. The reserve is 4 GiB or a quarter of RAM,
    /// whichever is larger, so big machines keep proportionally more room.
    pub fn model_budget_bytes(&self) -> u64 {
        let reserve = (self.total_ram_bytes / 4).max(OS_RESERVE);
        self.total_ram_bytes.saturating_sub(reserve)
    }

    /// Estimated runtime need for a file of `file_bytes` on this machine.
    /// Vulkan and CUDA load without mmap, so they get a wider margin.
    pub fn runtime_need_bytes(&self, file_bytes: u64) -> u64 {
        runtime_need_bytes_for(file_bytes, &self.accelerator)
    }
}

fn host_arch_labels() -> (String, String) {
    let process = std::env::consts::ARCH.to_string();
    let os = if super::gpu::windows_host_is_arm64() {
        "aarch64".into()
    } else {
        process.clone()
    };
    (process, os)
}

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * 1024 * 1024;
/// Smallest RAM reserve kept out of the model budget.
const OS_RESERVE: u64 = 4 * GIB;

/// Estimated runtime need for a GGUF of `file_bytes` (weights + KV/overhead).
/// Metal, CPU, and OpenCL keep mmap. Vulkan and CUDA load without mmap
/// (`--load-mode none`): weights go to VRAM, but a card too small for them
/// spills into shared system memory, and the driver keeps staging buffers.
/// 1.5x covers that without counting a full second copy.
pub fn runtime_need_bytes(file_bytes: u64) -> u64 {
    runtime_need_bytes_for(file_bytes, "")
}

fn runtime_need_bytes_for(file_bytes: u64, accelerator: &str) -> u64 {
    let copies = if matches!(accelerator, "Vulkan" | "CUDA") {
        1.5
    } else {
        1.15
    };
    (file_bytes as f64 * copies) as u64 + 2 * GIB
}

/// A curated, ordered catalog used for the first-run recommendation.
/// Rows are hardcoded, never fetched. They are general document models
/// (mixed-language shelves, chat, recipes). Coding checkpoints and
/// single-language specialists are not listed; Explore can still find them.
///
/// Order is capability, highest first (`CatalogStanding::sort_key`), then
/// smaller same-family fallbacks so lower RAM bands still have a pick.
/// The default install is the first row that fits RAM.
///
/// Missing an Artificial Analysis Progress Index is not a skip. A
/// new model may sit above scored rows when published benches show a
/// clear lead over the current pick for the bands it would take; mark
/// that `CatalogStanding::BenchLead`. The app never fetches AA or
/// leaderboards — this standing is chosen on the dev machine.
pub struct CatalogEntry {
    pub name: &'static str,
    pub family: &'static str,
    pub provider: &'static str,
    pub standing: CatalogStanding,
    pub hf_repo: &'static str,
    /// Quant file to download (`Q6_K`, `IQ3_XXS`). `None` uses the usual
    /// order (Q4_K_M first). Rows of the same model at several quants sit
    /// largest first, so the first that fits is the best file for the RAM.
    pub quant: Option<&'static str>,
    /// Only offered on machines with at least this much RAM (GiB). Keeps a
    /// file that fits smaller machines for the bands that should get it.
    pub min_ram_gib: u64,
    pub approx_bytes: u64,
    pub license: &'static str,
    pub released: &'static str,
    pub blurb: &'static str,
}

impl CatalogEntry {
    /// `repo` or `repo:QUANT`, as an install records it.
    pub fn reference(&self) -> String {
        match self.quant {
            Some(quant) => format!("{}:{quant}", self.hf_repo),
            None => self.hf_repo.to_string(),
        }
    }
}

/// Why a catalog row sits where it does. Higher [`sort_key`](Self::sort_key)
/// is stronger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogStanding {
    /// Artificial Analysis Progress Index v1 (it replaced the
    /// Intelligence Index in November 2026; the scale runs to ~350).
    Scored(u16),
    /// No Progress Index yet. Benches beat the scored document pick
    /// whose index is `above`; the row sorts just above that score.
    BenchLead { above: u16 },
}

impl CatalogStanding {
    /// Family heads in `CATALOG` must appear in this order, descending.
    pub const fn sort_key(self) -> u16 {
        match self {
            Self::Scored(score) => score * 2,
            Self::BenchLead { above } => above * 2 + 1,
        }
    }
}

pub const CATALOG: &[CatalogEntry] = &[
    // No Progress Index yet. Its card beats Qwen3.8 27B on every shared
    // bench (Terminal-Bench 2.1 81.2 vs 71.9, HLE 48.0 vs 31.3, SciCode
    // 53.8 vs 43.6). Qwen4 35B A3B's card shares none of those benches, so
    // the two were not compared; it stays above Qwen4 for 128 GB machines, as
    // in 1.3.2. 122B MoE, 8 of 256 experts active, so it decodes faster
    // than a dense 27B. Q6_K for 192 GB+, Q4_K_M for 128 GB, IQ3_XXS only where Q4 misses
    // (Windows 128 GB). 96 GB machines get Qwen4 35B A3B instead: no 3-bit file.
    CatalogEntry {
        name: "Ornith-1.5 122B",
        family: "Ornith",
        provider: "DeepReinforce",
        standing: CatalogStanding::BenchLead { above: 305 },
        hf_repo: "ornith-ai/Ornith-1.5-122B-GGUF",
        quant: Some("Q6_K"),
        min_ram_gib: 0,
        approx_bytes: 97637 * MIB,
        license: "MIT",
        released: "2026-10",
        blurb: "Many languages. The strongest pick, for computers with 96 GB of memory or more.",
    },
    CatalogEntry {
        name: "Ornith-1.5 122B",
        family: "Ornith",
        provider: "DeepReinforce",
        standing: CatalogStanding::BenchLead { above: 305 },
        hf_repo: "ornith-ai/Ornith-1.5-122B-GGUF",
        quant: Some("Q4_K_M"),
        min_ram_gib: 0,
        approx_bytes: 72330 * MIB,
        license: "MIT",
        released: "2026-10",
        blurb: "Many languages. The strongest pick, for computers with 96 GB of memory or more.",
    },
    CatalogEntry {
        name: "Ornith-1.5 122B",
        family: "Ornith",
        provider: "DeepReinforce",
        standing: CatalogStanding::BenchLead { above: 305 },
        hf_repo: "unsloth/Ornith-1.5-122B-GGUF",
        quant: Some("IQ3_XXS"),
        min_ram_gib: 100,
        approx_bytes: 47221 * MIB,
        license: "MIT",
        released: "2026-10",
        blurb: "Many languages. The strongest pick, for computers with 96 GB of memory or more.",
    },
    // 35B MoE with 3B active, so it answers faster than the dense 27B. Its
    // 20B n-gram table makes the files large: Q4_K_M for 64 GB Macs and
    // 96 GB PCs, IQ4_XS where Q4_K_M misses (64 GB PCs with Vulkan or CUDA).
    // Unsloth and ggml-org split every quant in two; this repo has single
    // files. Needs llama.cpp 1.1.1 (b12969 or newer).
    CatalogEntry {
        name: "Qwen4 35B A3B",
        family: "Qwen",
        provider: "Alibaba",
        standing: CatalogStanding::Scored(305),
        hf_repo: "bartowski/Qwen4-35B-A3B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 35580 * MIB,
        license: "Apache-2.0",
        released: "2026-12",
        blurb: "Many languages. Fast and strong on documents, for computers with 64 GB of memory or more.",
    },
    CatalogEntry {
        name: "Qwen4 35B A3B",
        family: "Qwen",
        provider: "Alibaba",
        standing: CatalogStanding::Scored(305),
        hf_repo: "bartowski/Qwen4-35B-A3B-GGUF",
        quant: Some("IQ4_XS"),
        min_ram_gib: 0,
        approx_bytes: 30734 * MIB,
        license: "Apache-2.0",
        released: "2026-12",
        blurb: "Many languages. Fast and strong on documents, for computers with 64 GB of memory or more.",
    },
    CatalogEntry {
        name: "Qwen3.8 27B",
        family: "Qwen",
        provider: "Alibaba",
        standing: CatalogStanding::Scored(298),
        hf_repo: "unsloth/Qwen3.8-27B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 15797 * MIB,
        license: "Apache-2.0",
        released: "2026-08",
        blurb: "Many languages. Strong on documents and everyday writing.",
    },
    CatalogEntry {
        name: "Muse Glimmer",
        family: "Muse",
        provider: "Meta",
        standing: CatalogStanding::Scored(268),
        hf_repo: "unsloth/Muse-Glimmer-30B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 15143 * MIB,
        license: "Apache-2.0",
        released: "2026-08",
        blurb: "From Meta. Needs a computer with plenty of memory.",
    },
    CatalogEntry {
        name: "Gemma 4 31B",
        family: "Gemma",
        provider: "Google",
        standing: CatalogStanding::Scored(253),
        hf_repo: "unsloth/gemma-4-31B-it-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 17475 * MIB,
        license: "Apache-2.0",
        released: "2026-04",
        blurb: "Larger Gemma from Google. Big download.",
    },
    CatalogEntry {
        name: "Gemma 4 26B A4B",
        family: "Gemma",
        provider: "Google",
        standing: CatalogStanding::Scored(243),
        hf_repo: "unsloth/gemma-4-26B-A4B-it-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 16162 * MIB,
        license: "Apache-2.0",
        released: "2026-03",
        blurb: "Larger Gemma from Google. Big download.",
    },
    CatalogEntry {
        name: "Ornith-1.5 9B",
        family: "Ornith",
        provider: "DeepReinforce",
        standing: CatalogStanding::BenchLead { above: 232 },
        hf_repo: "ornith-ai/Ornith-1.5-9B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 5512 * MIB,
        license: "MIT",
        released: "2026-08",
        blurb: "Many languages. Documents and everyday writing on computers with 16 GB of memory.",
    },
    CatalogEntry {
        name: "Gemma 4 12B",
        family: "Gemma",
        provider: "Google",
        standing: CatalogStanding::Scored(232),
        hf_repo: "unsloth/gemma-4-12b-it-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 6792 * MIB,
        license: "Apache-2.0",
        released: "2026-05",
        blurb: "From Google. Documents and chat.",
    },
    CatalogEntry {
        name: "Qwen3.5 4B",
        family: "Qwen",
        provider: "Alibaba",
        standing: CatalogStanding::Scored(231),
        hf_repo: "unsloth/Qwen3.5-4B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 2614 * MIB,
        license: "Apache-2.0",
        released: "2026-03",
        blurb: "Many languages. Documents and everyday writing on computers with 8 GB of memory.",
    },
    CatalogEntry {
        name: "LFM3 1.7B",
        family: "LFM",
        provider: "Liquid AI",
        standing: CatalogStanding::Scored(230),
        hf_repo: "LiquidAI/LFM3-1.7B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 1049 * MIB,
        license: "LFM Open License v1.0",
        released: "2026-10",
        blurb: "Many languages. A small file for everyday writing.",
    },
    CatalogEntry {
        name: "Granite 4.2 30B",
        family: "Granite",
        provider: "IBM",
        standing: CatalogStanding::Scored(228),
        hf_repo: "ibm-granite/granite-4.2-30b-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 16900 * MIB,
        license: "Apache-2.0",
        released: "2026-08",
        blurb: "From IBM. Needs a computer with plenty of memory.",
    },
    CatalogEntry {
        name: "gpt-oss 20B",
        family: "GPT",
        provider: "OpenAI",
        standing: CatalogStanding::Scored(218),
        hf_repo: "unsloth/gpt-oss-20b-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 11086 * MIB,
        license: "Apache-2.0",
        released: "2025-08",
        blurb: "Open weights from OpenAI.",
    },
    CatalogEntry {
        name: "Granite 4.2 8B",
        family: "Granite",
        provider: "IBM",
        standing: CatalogStanding::Scored(215),
        hf_repo: "ibm-granite/granite-4.2-8b-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 5100 * MIB,
        license: "Apache-2.0",
        released: "2026-08",
        blurb: "From IBM. Documents and chat.",
    },
    CatalogEntry {
        name: "Magistral Small 1.2",
        family: "Mistral",
        provider: "Mistral",
        standing: CatalogStanding::Scored(203),
        hf_repo: "unsloth/Magistral-Small-2509-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 13670 * MIB,
        license: "Apache-2.0",
        released: "2025-09",
        blurb: "From Mistral. Thinks before answering.",
    },
    CatalogEntry {
        name: "Granite 4.2 3B",
        family: "Granite",
        provider: "IBM",
        standing: CatalogStanding::Scored(197),
        hf_repo: "ibm-granite/granite-4.2-3b-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 2140 * MIB,
        license: "Apache-2.0",
        released: "2026-08",
        blurb: "Small file, short answers.",
    },
    CatalogEntry {
        name: "Gemma 4 E4B",
        family: "Gemma",
        provider: "Google",
        standing: CatalogStanding::Scored(188),
        hf_repo: "unsloth/gemma-4-E4B-it-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 4747 * MIB,
        license: "Apache-2.0",
        released: "2026-03",
        blurb: "From Google. A smaller Gemma for tighter memory.",
    },
    CatalogEntry {
        name: "Qwen3.5 2B",
        family: "Qwen",
        provider: "Alibaba",
        standing: CatalogStanding::Scored(178),
        hf_repo: "unsloth/Qwen3.5-2B-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 1222 * MIB,
        license: "Apache-2.0",
        released: "2026-01",
        blurb: "For trying Rebost without waiting.",
    },
    CatalogEntry {
        name: "Ministral 3 14B",
        family: "Mistral",
        provider: "Mistral",
        standing: CatalogStanding::Scored(178),
        hf_repo: "unsloth/Ministral-3-14B-Instruct-2512-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 7857 * MIB,
        license: "Apache-2.0",
        released: "2025-12",
        blurb: "Comfortable with long documents.",
    },
    CatalogEntry {
        name: "Ministral 3 8B",
        family: "Mistral",
        provider: "Mistral",
        standing: CatalogStanding::Scored(169),
        hf_repo: "unsloth/Ministral-3-8B-Instruct-2512-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 4958 * MIB,
        license: "Apache-2.0",
        released: "2025-12",
        blurb: "Quicker replies.",
    },
    CatalogEntry {
        name: "Ministral 3 3B",
        family: "Mistral",
        provider: "Mistral",
        standing: CatalogStanding::Scored(152),
        hf_repo: "unsloth/Ministral-3-3B-Instruct-2512-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 2047 * MIB,
        license: "Apache-2.0",
        released: "2025-12",
        blurb: "Fits when memory is tight.",
    },
    CatalogEntry {
        name: "Phi-4 Mini",
        family: "Phi",
        provider: "Microsoft",
        standing: CatalogStanding::Scored(135),
        hf_repo: "unsloth/Phi-4-mini-instruct-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 2376 * MIB,
        license: "MIT",
        released: "2024-12",
        blurb: "From Microsoft. Careful answers in a small file.",
    },
    CatalogEntry {
        name: "Gemma 3 1B",
        family: "Gemma",
        provider: "Google",
        standing: CatalogStanding::Scored(100),
        hf_repo: "unsloth/gemma-3-1b-it-GGUF",
        quant: None,
        min_ram_gib: 0,
        approx_bytes: 769 * MIB,
        license: "Gemma",
        released: "2025-03",
        blurb: "Smallest pick. Installs in a minute.",
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub name: String,
    pub reference: String,
    pub provider: String,
    pub approx_bytes: u64,
    pub license: String,
    pub released: String,
    pub blurb: String,
}

fn to_recommendation(entry: &CatalogEntry) -> Recommendation {
    Recommendation {
        name: entry.name.to_string(),
        reference: entry.reference(),
        provider: entry.provider.to_string(),
        approx_bytes: entry.approx_bytes,
        license: entry.license.to_string(),
        released: entry.released.to_string(),
        blurb: localized_blurb(entry),
    }
}

fn blurb_slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn localized_blurb(entry: &CatalogEntry) -> String {
    let key = format!("catalog.blurbs.{}", blurb_slug(entry.name));
    let text = rust_i18n::t!(&key).to_string();
    if text.is_empty() || text == key {
        entry.blurb.to_string()
    } else {
        text
    }
}

fn fits(entry: &CatalogEntry, profile: &MachineProfile) -> bool {
    profile.total_ram_bytes >= entry.min_ram_gib * GIB
        && profile.runtime_need_bytes(entry.approx_bytes) <= profile.model_budget_bytes()
}

fn forced_recommend() -> Option<&'static CatalogEntry> {
    let name = std::env::var("REBOST_FORCE_RECOMMEND").ok()?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    CATALOG
        .iter()
        .chain(BAND_ONLY)
        .find(|entry| entry.name.eq_ignore_ascii_case(name))
}

/// Rows that only [`RAM_BAND_PICKS`] offer. Nanbeige4.3 3B is tagged English
/// and Chinese only, so it is not a `CATALOG` row for mixed-language shelves,
/// but no scored row that fits up to 14 GiB comes close: Progress Index 281
/// from a 2.6 GiB file. It answered the English, Spanish and Catalan quality
/// gate correctly and with citations.
pub const BAND_ONLY: &[CatalogEntry] = &[CatalogEntry {
    name: "Nanbeige4.3 3B",
    family: "Nanbeige",
    provider: "Nanbeige",
    standing: CatalogStanding::Scored(281),
    hf_repo: "Nanbeige/Nanbeige4.3-3B-GGUF",
    quant: None,
    min_ram_gib: 0,
    approx_bytes: 2664 * MIB,
    license: "Apache-2.0",
    released: "2026-12",
    blurb: "Strong answers from a small file.",
}];

/// RAM bands with a fixed pick, even when a higher-scoring row would squeeze
/// in or the pick itself is over the budget. Machines sold as 8 GB report a
/// little more or less, and 16 GB PCs that lend 2 GB to integrated graphics
/// report under 14 GiB, so the bands end between those sizes.
/// - Under 8 GB: LFM3 1.7B, so the OS and Shelves keep their room.
/// - 8 GB to 14 GiB: Nanbeige4.3 3B. At 8 GB it is over the budget, whose
///   2 GiB allowance assumes a wide context; with the 4k context these
///   machines get, weights, cache and buffers use about 3.1 GiB on Metal.
const RAM_BAND_PICKS: &[(u64, &str)] = &[(7 * GIB, "LFM3 1.7B"), (14 * GIB, "Nanbeige4.3 3B")];

fn band_pick(profile: &MachineProfile) -> Option<&'static CatalogEntry> {
    let (_, name) = RAM_BAND_PICKS
        .iter()
        .find(|(max_ram, _)| profile.total_ram_bytes <= *max_ram)?;
    CATALOG
        .iter()
        .chain(BAND_ONLY)
        .find(|entry| entry.name == *name)
}

fn pick(profile: &MachineProfile) -> &'static CatalogEntry {
    forced_recommend()
        .or_else(|| band_pick(profile))
        .or_else(|| CATALOG.iter().find(|entry| fits(entry, profile)))
        .unwrap_or(&CATALOG[CATALOG.len() - 1])
}

/// Recommended model: the first catalog row that fits in RAM
/// with headroom. Catalog order is capability (`CatalogStanding`), not a
/// live leaderboard fetch.
pub fn recommend(profile: &MachineProfile) -> Recommendation {
    to_recommendation(pick(profile))
}

/// The catalog row for a GGUF file someone downloaded themselves: the model
/// whose repository name is in the file name (the longest, when several
/// are), on the row for the file's quant when the catalog has one.
pub fn entry_for_file(file: &str) -> Option<&'static CatalogEntry> {
    let squash = |text: &str| -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let file_key = squash(file);
    // `max_by_key` keeps the last of equals: reversed, the largest file.
    CATALOG
        .iter()
        .chain(BAND_ONLY)
        .rev()
        .filter_map(|entry| {
            let repo = entry.hf_repo.rsplit('/').next().unwrap_or(entry.hf_repo);
            let model_key = squash(repo.trim_end_matches("-GGUF"));
            let same_quant = entry
                .quant
                .is_some_and(|quant| super::models::file_has_quant(file, quant));
            file_key
                .contains(&model_key)
                .then_some((entry, (model_key.len(), same_quant)))
        })
        .max_by_key(|(_, rank)| *rank)
        .map(|(entry, _)| entry)
}

/// Other-family document rows that fit and are a smaller download
/// than the primary. One sibling per family (the largest that still fits).
fn alt_candidates<'a>(
    profile: &'a MachineProfile,
    primary: &'a CatalogEntry,
) -> Vec<&'a CatalogEntry> {
    let mut by_family: Vec<&CatalogEntry> = Vec::new();
    for entry in CATALOG {
        if entry.name == primary.name || entry.family == primary.family {
            continue;
        }
        if !fits(entry, profile) {
            continue;
        }
        if entry.approx_bytes >= primary.approx_bytes {
            continue;
        }
        match by_family
            .iter_mut()
            .find(|picked| picked.family == entry.family)
        {
            Some(existing) => {
                if entry.approx_bytes > existing.approx_bytes {
                    *existing = entry;
                }
            }
            None => by_family.push(entry),
        }
    }
    by_family
}

/// Up to `n` smaller catalog models that also fit, each a different family.
/// First is the strongest *step-down* (file ≤80% of the primary) so a
/// near-twin like Muse does not beat Ornith next to Qwen 27B. If nothing
/// is that much smaller, first is the strongest smaller row. Second is
/// the remaining row whose file is closest to the primary.
pub fn smaller_alternatives(profile: &MachineProfile, n: usize) -> Vec<Recommendation> {
    if n == 0 {
        return Vec::new();
    }
    let primary = pick(profile);
    if band_pick(profile).is_some() {
        return small_machine_alternatives(profile, primary, n);
    }
    let candidates = alt_candidates(profile, primary);
    let step_max = primary.approx_bytes.saturating_mul(80) / 100;
    let step_downs: Vec<&CatalogEntry> = candidates
        .iter()
        .copied()
        .filter(|entry| entry.approx_bytes <= step_max)
        .collect();
    let capable_pool = if step_downs.is_empty() {
        candidates.as_slice()
    } else {
        step_downs.as_slice()
    };

    let mut chosen: Vec<&CatalogEntry> = Vec::new();
    if let Some(capable) = capable_pool
        .iter()
        .max_by(|a, b| {
            a.standing
                .sort_key()
                .cmp(&b.standing.sort_key())
                .then(a.approx_bytes.cmp(&b.approx_bytes))
        })
        .copied()
    {
        chosen.push(capable);
    }
    if n >= 2 && !chosen.is_empty() {
        if let Some(near) = candidates
            .iter()
            .filter(|entry| entry.name != chosen[0].name)
            .min_by(|a, b| {
                let da = a.approx_bytes.abs_diff(primary.approx_bytes);
                let db = b.approx_bytes.abs_diff(primary.approx_bytes);
                da.cmp(&db)
                    .then(b.standing.sort_key().cmp(&a.standing.sort_key()))
            })
            .copied()
        {
            chosen.push(near);
        }
    }
    chosen.truncate(n);
    chosen.into_iter().map(to_recommendation).collect()
}

/// On small machines the pick is the smallest good file, so nothing useful
/// is smaller. Offer the strongest other families that still fit instead.
fn small_machine_alternatives(
    profile: &MachineProfile,
    primary: &CatalogEntry,
    n: usize,
) -> Vec<Recommendation> {
    let mut families: Vec<&str> = vec![primary.family];
    let mut out = Vec::new();
    for entry in CATALOG {
        if out.len() >= n {
            break;
        }
        if families.contains(&entry.family) || !fits(entry, profile) {
            continue;
        }
        families.push(entry.family);
        out.push(to_recommendation(entry));
    }
    out
}

/// Up to `n` catalog models for this machine that are not already
/// installed. Same as first run: the pick, then smaller alternatives from
/// other families.
pub fn uninstalled_suggestions(
    profile: &MachineProfile,
    installed_references: &[&str],
    n: usize,
) -> Vec<Recommendation> {
    if n == 0 {
        return Vec::new();
    }
    let skip = |reference: &str| {
        installed_references
            .iter()
            .any(|installed| installed.eq_ignore_ascii_case(reference))
    };
    let mut out = Vec::new();
    let primary = recommend(profile);
    if !skip(&primary.reference) {
        out.push(primary);
    }
    for alt in smaller_alternatives(profile, n) {
        if skip(&alt.reference) {
            continue;
        }
        if out.iter().any(|picked| picked.reference == alt.reference) {
            continue;
        }
        out.push(alt);
        if out.len() >= n {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommendation_scales_with_ram() {
        let mk = |gb: u64| MachineProfile {
            total_ram_bytes: gb * GIB,
            cpu: "test".into(),
            accelerator: "Metal".into(),
            free_disk_bytes: 500 * GIB,
            process_arch: "test".into(),
            os_arch: "test".into(),
        };
        assert_eq!(recommend(&mk(96)).name, "Qwen4 35B A3B");
        assert_eq!(recommend(&mk(64)).name, "Qwen4 35B A3B");
        assert_eq!(recommend(&mk(48)).name, "Qwen3.8 27B");
        assert_eq!(recommend(&mk(32)).name, "Qwen3.8 27B");
        assert_eq!(recommend(&mk(24)).name, "Ornith-1.5 9B");
        assert_eq!(recommend(&mk(16)).name, "Ornith-1.5 9B");
        assert_eq!(recommend(&mk(8)).name, "Nanbeige4.3 3B");
        assert_eq!(recommend(&mk(4)).name, "LFM3 1.7B");
        assert_eq!(recommend(&mk(2)).name, "LFM3 1.7B");

        let alts48: Vec<_> = smaller_alternatives(&mk(48), 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(alts48, ["Ornith-1.5 9B", "Muse Glimmer"]);
        let alts24: Vec<_> = smaller_alternatives(&mk(24), 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(alts24, ["Qwen3.5 4B", "Granite 4.2 8B"]);
        assert_eq!(
            smaller_alternatives(&mk(16), 2)
                .into_iter()
                .map(|r| r.name)
                .collect::<Vec<_>>(),
            ["Qwen3.5 4B", "Granite 4.2 8B"]
        );
        assert_eq!(
            smaller_alternatives(&mk(8), 2)
                .into_iter()
                .map(|r| r.name)
                .collect::<Vec<_>>(),
            ["LFM3 1.7B", "Qwen3.5 2B"]
        );
        assert!(smaller_alternatives(&mk(4), 2).is_empty());

        let windows = |gb: u64, accel: &str| MachineProfile {
            accelerator: accel.into(),
            ..mk(gb)
        };
        assert_eq!(recommend(&windows(16, "CUDA")).name, "Ornith-1.5 9B");
        assert_eq!(recommend(&windows(16, "Vulkan")).name, "Ornith-1.5 9B");
        assert_eq!(recommend(&windows(48, "Vulkan")).name, "Qwen3.8 27B");
        assert_eq!(recommend(&mk(12)).name, "Nanbeige4.3 3B");
        assert_eq!(recommend(&windows(12, "CUDA")).name, "Nanbeige4.3 3B");
        let shares_memory_with_graphics = MachineProfile {
            total_ram_bytes: 14 * GIB - 100 * MIB,
            ..windows(16, "Vulkan")
        };
        assert_eq!(
            recommend(&shares_memory_with_graphics).name,
            "Nanbeige4.3 3B"
        );

        let reference = |profile: &MachineProfile| recommend(profile).reference;
        assert_eq!(reference(&mk(64)), "bartowski/Qwen4-35B-A3B-GGUF");
        assert_eq!(reference(&mk(96)), "bartowski/Qwen4-35B-A3B-GGUF");
        assert_eq!(
            reference(&windows(96, "CUDA")),
            "bartowski/Qwen4-35B-A3B-GGUF"
        );
        assert_eq!(
            reference(&windows(64, "Vulkan")),
            "bartowski/Qwen4-35B-A3B-GGUF:IQ4_XS"
        );
        assert_eq!(reference(&mk(128)), "ornith-ai/Ornith-1.5-122B-GGUF:Q4_K_M");
        assert_eq!(
            reference(&windows(128, "CUDA")),
            "unsloth/Ornith-1.5-122B-GGUF:IQ3_XXS"
        );
        assert_eq!(
            reference(&windows(192, "CUDA")),
            "ornith-ai/Ornith-1.5-122B-GGUF:Q4_K_M"
        );
        assert_eq!(reference(&mk(192)), "ornith-ai/Ornith-1.5-122B-GGUF:Q6_K");
        assert_eq!(reference(&mk(256)), "ornith-ai/Ornith-1.5-122B-GGUF:Q6_K");
    }

    #[test]
    fn family_heads_descend_by_standing() {
        let mut seen = std::collections::HashSet::new();
        let mut keys = Vec::new();
        for entry in CATALOG {
            if seen.insert(entry.family) {
                keys.push((entry.family, entry.standing.sort_key()));
            }
        }
        let mut sorted = keys.clone();
        sorted.sort_by_key(|(_, key)| std::cmp::Reverse(*key));
        assert_eq!(
            keys, sorted,
            "first row of each family must be capability order"
        );
    }

    #[test]
    fn bench_lead_sorts_just_above_the_score_it_beats() {
        assert!(
            CatalogStanding::BenchLead { above: 22 }.sort_key()
                > CatalogStanding::Scored(22).sort_key()
        );
        assert!(
            CatalogStanding::BenchLead { above: 22 }.sort_key()
                < CatalogStanding::Scored(23).sort_key()
        );
    }

    #[test]
    fn ornith_sits_between_gemma_26b_and_gemma_12b() {
        let standing = |name: &str| {
            CATALOG
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.standing.sort_key())
                .expect(name)
        };
        let ornith = standing("Ornith-1.5 9B");
        assert!(standing("Gemma 4 26B A4B") > ornith);
        assert!(ornith > standing("Granite 4.2 30B"));
        assert!(ornith > standing("Gemma 4 12B"));
        assert!(ornith > standing("Gemma 4 E4B"));
        assert!(ornith > standing("gpt-oss 20B"));
        assert!(standing("Qwen3.5 4B") <= standing("Gemma 4 12B"));
        assert!(standing("Qwen3.5 4B") > standing("gpt-oss 20B"));
        assert_eq!(
            CATALOG
                .iter()
                .position(|entry| entry.name == "Ornith-1.5 9B"),
            CATALOG
                .iter()
                .position(|entry| entry.name == "Gemma 4 26B A4B")
                .map(|i| i + 1)
        );
    }

    #[test]
    fn files_downloaded_by_hand_find_their_catalog_row() {
        let row = |file: &str| entry_for_file(file).map(CatalogEntry::reference);
        assert_eq!(
            row("Qwen3.8-27B-Q4_K_M.gguf").as_deref(),
            Some("unsloth/Qwen3.8-27B-GGUF")
        );
        // bartowski puts the publisher in front.
        assert_eq!(
            row("Qwen_Qwen4-35B-A3B-Q5_K_M.gguf").as_deref(),
            Some("bartowski/Qwen4-35B-A3B-GGUF")
        );
        assert_eq!(
            row("Ornith-1.5-122B-Q4_K_M.gguf").as_deref(),
            Some("ornith-ai/Ornith-1.5-122B-GGUF:Q4_K_M")
        );
        assert_eq!(
            row("Ornith-1.5-122B-UD-IQ3_XXS.gguf").as_deref(),
            Some("unsloth/Ornith-1.5-122B-GGUF:IQ3_XXS")
        );
        // A quant the catalog doesn't carry is still the same model.
        assert_eq!(
            entry_for_file("ornith-1.5-122b-q8_0.gguf").map(|entry| entry.name),
            Some("Ornith-1.5 122B")
        );
        assert_eq!(
            entry_for_file("Nanbeige4.3-3B-Q4_K_M.gguf").map(|entry| entry.name),
            Some("Nanbeige4.3 3B")
        );
        assert_eq!(row("our-finetune-Q4_K_M.gguf"), None);
    }

    #[test]
    fn uninstalled_suggestions_skip_installed_models() {
        let mk = |gb: u64| MachineProfile {
            total_ram_bytes: gb * GIB,
            cpu: "test".into(),
            accelerator: "Metal".into(),
            free_disk_bytes: 500 * GIB,
            process_arch: "test".into(),
            os_arch: "test".into(),
        };
        let none: Vec<_> = uninstalled_suggestions(&mk(48), &[], 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(none, ["Qwen3.8 27B", "Ornith-1.5 9B"]);

        let installed = recommend(&mk(48)).reference;
        let skipped: Vec<_> = uninstalled_suggestions(&mk(48), &[&installed], 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(skipped, ["Ornith-1.5 9B", "Muse Glimmer"]);

        let kept = uninstalled_suggestions(&mk(48), &[&installed], 1)
            .remove(0)
            .reference;
        let both: Vec<_> = uninstalled_suggestions(&mk(48), &[&installed, &kept], 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert!(!both.iter().any(|name| name == "Ornith-1.5 9B"));
        assert!(!both.iter().any(|name| name == "Qwen3.8 27B"));
        let small = |gb: u64| -> Vec<String> {
            uninstalled_suggestions(&mk(gb), &[], 2)
                .into_iter()
                .map(|r| r.name)
                .collect()
        };
        assert_eq!(small(8), ["Nanbeige4.3 3B", "LFM3 1.7B"]);
        assert_eq!(small(4), ["LFM3 1.7B"]);
    }

    #[test]
    fn gemma_license_strings_match_upstream_policy() {
        // Gemma 4 is Apache-2.0; Gemma 3 (and earlier) stay on Gemma Terms.
        // https://opensource.googleblog.com/2026/03/gemma-4-expanding-the-gemmaverse-with-apache-20.html
        for entry in CATALOG {
            if entry.name.starts_with("Gemma 4") {
                assert_eq!(entry.license, "Apache-2.0", "{}", entry.name);
            }
            if entry.name.starts_with("Gemma 3") {
                assert_eq!(entry.license, "Gemma", "{}", entry.name);
            }
        }
    }

    #[test]
    fn vulkan_counts_a_wider_margin_than_metal() {
        let mk = |accel: &str| MachineProfile {
            total_ram_bytes: 16 * GIB,
            cpu: "test".into(),
            accelerator: accel.into(),
            free_disk_bytes: 500 * GIB,
            process_arch: "test".into(),
            os_arch: "test".into(),
        };
        let file = 7 * GIB;
        let metal = mk("Metal");
        let vulkan = mk("Vulkan");
        assert_eq!(vulkan.runtime_need_bytes(file), 25 * GIB / 2);
        assert!(metal.runtime_need_bytes(file) < vulkan.runtime_need_bytes(file));
        assert!(metal.runtime_need_bytes(file) <= metal.model_budget_bytes());
        assert!(vulkan.runtime_need_bytes(file) > vulkan.model_budget_bytes());
    }

    #[test]
    fn budget_keeps_four_gib_or_a_quarter() {
        let mk = |gb: u64| MachineProfile {
            total_ram_bytes: gb * GIB,
            cpu: "test".into(),
            accelerator: "Metal".into(),
            free_disk_bytes: 500 * GIB,
            process_arch: "test".into(),
            os_arch: "test".into(),
        };
        assert_eq!(mk(8).model_budget_bytes(), 4 * GIB);
        assert_eq!(mk(16).model_budget_bytes(), 12 * GIB);
        assert_eq!(mk(24).model_budget_bytes(), 18 * GIB);
        assert_eq!(mk(64).model_budget_bytes(), 48 * GIB);
        assert_eq!(mk(2).model_budget_bytes(), 0);
    }

    #[test]
    fn blurb_slug_matches_catalog_keys() {
        assert_eq!(blurb_slug("Qwen3.8 27B"), "qwen3_8_27b");
        assert_eq!(blurb_slug("gpt-oss 20B"), "gpt_oss_20b");
        assert_eq!(blurb_slug("Gemma 4 E4B"), "gemma_4_e4b");
        assert_eq!(blurb_slug("Muse Glimmer"), "muse_glimmer");
        assert_eq!(blurb_slug("Phi-4 Mini"), "phi_4_mini");
        assert_eq!(blurb_slug("Granite 4.2 3B"), "granite_4_2_3b");
        assert_eq!(blurb_slug("Gemma 4 26B A4B"), "gemma_4_26b_a4b");
        assert_eq!(blurb_slug("Magistral Small 1.2"), "magistral_small_1_2");
        assert_eq!(blurb_slug("LFM3 1.7B"), "lfm3_1_7b");
    }

    #[test]
    fn english_blurb_matches_catalog_source() {
        let rec = to_recommendation(&CATALOG[0]);
        assert_eq!(rec.blurb, CATALOG[0].blurb);
    }
}
