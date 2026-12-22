//! Stable catalog keys at the boundary between internal failures and the UI.

pub(crate) fn code(message: &str) -> &str {
    let text = message.trim();
    if text == "cancelled"
        || ["errors.", "images.", "voice.", "documents."]
            .iter()
            .any(|prefix| text.starts_with(prefix))
    {
        return text;
    }
    let lower = text.to_lowercase();
    const CAUSES: &[(&str, &[&str])] = &[
        ("images.startFailed", &["image-start-failed"]),
        ("images.unavailable", &["image-unavailable"]),
        ("images.tooLarge", &["image-too-large"]),
        ("images.format", &["image-format"]),
        ("images.tooMany", &["image-count"]),
        ("images.limitsChanged", &["image-limits-changed"]),
        ("images.missing", &["image-missing"]),
        ("images.storageFull", &["image-storage-full"]),
        ("images.invalid", &["image-invalid"]),
        ("errors.aiBusy", &["ai-busy"]),
        ("errors.aiInUse", &["ai-in-use"]),
        ("errors.aiMissing", &["ai-missing", "model file missing"]),
        ("errors.modelsFolderMissing", &["models-folder-missing"]),
        ("errors.modelsFolderFull", &["models-folder-full"]),
        (
            "errors.modelsFolderNotWritable",
            &["models-folder-not-writable"],
        ),
        ("errors.modelsFolderAppData", &["models-folder-app-data"]),
        (
            "errors.modelsFolderNameTaken",
            &["models-folder-name-taken"],
        ),
        ("errors.modelsFolderNoAis", &["models-folder-no-ais"]),
        ("errors.modelsFolderNested", &["models-folder-nested"]),
        ("errors.setByOrganization", &["set-by-organization"]),
        ("voice.micDenied", &["mic-denied"]),
        ("voice.nothingHeard", &["mic-missing", "nothing-heard"]),
        ("voice.cpuUnsupported", &["voice-cpu"]),
        ("voice.off", &["voice-off"]),
        ("voice.failed", &["transcribe", "load voice model"]),
        ("errors.invalidId", &["invalid id"]),
        ("errors.notInShelf", &["not in a shelf", "not allowed"]),
        (
            "errors.notAvailable",
            &[
                "shelf not found",
                "file not found",
                "thread not found",
                "recipe not found",
                "source-missing",
            ],
        ),
        ("errors.needsAi", &["no ai model", "no model installed"]),
        ("errors.switchFailed", &["switch-failed"]),
        ("errors.incompatible", &["incompatible-format"]),
        ("errors.warmupFailed", &["warmup-failed"]),
        (
            "errors.generationFailed",
            &[
                "generation failed",
                "generation stalled",
                "empty generation",
                "chat stream",
            ],
        ),
        (
            "errors.verifyFailed",
            &["verification failed", "sha-256", "sha256", "checksum"],
        ),
        ("errors.downloadStalled", &["stalled"]),
        ("errors.rateLimited", &["rate-limited", "rate limited"]),
        ("errors.needsPermission", &["download failed (401"]),
        (
            "errors.downloadFailed",
            &[
                "download failed",
                "incomplete range",
                "range wrote",
                "server ignored range",
            ],
        ),
        (
            "errors.notReady",
            &[
                "llama-server",
                "health timeout",
                "no free port",
                "engine archive",
                "engine binary",
            ],
        ),
        (
            "errors.aiUnavailable",
            &[
                "gguf",
                "invalid model",
                "unsupported model",
                "no usable model",
                "no model layer",
            ],
        ),
        ("errors.noText", &["couldn't read any text"]),
        ("errors.unsupportedType", &["unsupported format"]),
        ("errors.badFileName", &["invalid file name"]),
    ];
    CAUSES
        .iter()
        .find(|(_, phrases)| phrases.iter().any(|phrase| lower.contains(phrase)))
        .map_or("errors.fallback", |(key, _)| *key)
}

pub(crate) fn download(message: &str) -> &str {
    match code(message) {
        "errors.fallback" => "errors.downloadFailed",
        key => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_cause_per_failure_without_diagnostic_detail() {
        for (detail, key) in [
            ("invalid id", "errors.invalidId"),
            ("not in a Shelf", "errors.notInShelf"),
            ("shelf not found", "errors.notAvailable"),
            ("no AI model installed yet", "errors.needsAi"),
            ("model file must be .gguf", "errors.aiUnavailable"),
            ("ai-in-use", "errors.aiInUse"),
            ("incompatible-format", "errors.incompatible"),
            (
                "SHA-256 mismatch: got abcd, expected efgh",
                "errors.verifyFailed",
            ),
            ("llama-server exited early (1)", "errors.notReady"),
            (
                "engine archive did not contain llama-server",
                "errors.notReady",
            ),
            ("generation stalled", "errors.generationFailed"),
            ("empty generation", "errors.generationFailed"),
            (
                "The download stalled. Check your connection and try again.",
                "errors.downloadStalled",
            ),
            (
                "download failed (401 Unauthorized)",
                "errors.needsPermission",
            ),
            (
                "download failed (500 Internal Server Error)",
                "errors.downloadFailed",
            ),
            ("warmup-failed", "errors.warmupFailed"),
            ("image-start-failed", "images.startFailed"),
            ("image-unavailable", "images.unavailable"),
            ("set-by-organization", "errors.setByOrganization"),
            ("Read /tmp/personal.txt.", "errors.fallback"),
        ] {
            assert_eq!(code(detail), key);
        }
        assert_eq!(download("warmup-failed"), code("warmup-failed"));
        assert_eq!(download("cancelled"), "cancelled");
        assert_eq!(download("unexpected details"), "errors.downloadFailed");
    }
}
