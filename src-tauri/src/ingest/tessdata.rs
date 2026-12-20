//! OCR language packs: Tesseract's fast models from `tessdata_fast`, pinned
//! to one commit by size and SHA-256. Catalan, English and Spanish ship with
//! Rebost. The others download from Settings into the app-data tessdata
//! folder, where OCR uses every pack it finds.

/// The `tessdata_fast` commit of the bundled packs and of every download.
const COMMIT: &str = "87416418657359cb625c412a48b6e1d6d41c29bd";

pub(crate) struct Pack {
    /// Tesseract's code, which names the file.
    pub code: &'static str,
    /// The interface catalog code that names the language in Settings.
    pub tag: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// Ships with Rebost and is never removed.
    pub bundled: bool,
}

const fn pack(code: &'static str, tag: &'static str, size: u64, sha256: &'static str) -> Pack {
    Pack {
        code,
        tag,
        size,
        sha256,
        bundled: false,
    }
}

const fn bundled(code: &'static str, tag: &'static str, size: u64, sha256: &'static str) -> Pack {
    Pack {
        bundled: true,
        ..pack(code, tag, size, sha256)
    }
}

pub(crate) static PACKS: [Pack; 17] = [
    bundled(
        "cat",
        "ca",
        1_146_012,
        "250db73cd5b380d2798581295dc12f20d0828cdb335a65d833d12dfdbf57117d",
    ),
    pack(
        "ces",
        "cs",
        3_795_684,
        "934bcaf97ef3348413263331131c9fa7f55f30db333c711929c124fb635f7e1b",
    ),
    pack(
        "dan",
        "da",
        2_580_059,
        "acb1fd074487a31d1294fcdfd7d7c673467ffd8aeacb2ccd61ebcbf04eb4e2fa",
    ),
    pack(
        "deu",
        "de",
        1_525_436,
        "19d219bbb6672c869d20a9636c6816a81eb9a71796cb93ebe0cb1530e2cdb22d",
    ),
    pack(
        "ell",
        "el",
        1_419_514,
        "4fba8a0b461038d51f1c20d043d4f2ac38c4e778f1b90830847f7bd8fa3ba726",
    ),
    bundled(
        "eng",
        "en",
        4_113_088,
        "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
    ),
    pack(
        "eus",
        "eu",
        5_175_921,
        "40e7418296c355d9fd9ca843d115c51e740089e576e887443e61704823cd6624",
    ),
    pack(
        "fin",
        "fi",
        7_865_732,
        "61a04cd62b507c3d9ae0e1cda399e6715ebf49dea9df47897c8acdcd3bd3e13c",
    ),
    pack(
        "fra",
        "fr",
        1_130_365,
        "ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca",
    ),
    pack(
        "glg",
        "gl",
        2_554_555,
        "7947619c5544d86849f563bd737ad90dbea9f5319fbd838c4747a7a1cd40b260",
    ),
    pack(
        "ita",
        "it",
        2_701_314,
        "b8f89e1e785118dac4d51ae042c029a64edb5c3ee42ef73027a6d412748d8827",
    ),
    pack(
        "jpn",
        "ja",
        2_471_260,
        "1f5de9236d2e85f5fdf4b3c500f2d4926f8d9449f28f5394472d9e8d83b91b4d",
    ),
    pack(
        "nld",
        "nl",
        6_050_296,
        "ced0e5e046a84c908a6aa7accbef9a232c4a5d9a8276691b81c6ee64d02963f6",
    ),
    pack(
        "nor",
        "nb",
        3_610_079,
        "0451eb4f8049ae78196806bf878a389a2f40f1386fe038568cf4441226ba6ef2",
    ),
    pack(
        "por",
        "pt",
        1_982_756,
        "c4932b937207a9514b7514d518b931a99938c02a28a5a5a553f8599ed58b7deb",
    ),
    bundled(
        "spa",
        "es",
        2_294_433,
        "6f2e04d02774a18f01bed44b1111f2cd7f3ba7ac9dc4373cd3f898a40ea6b464",
    ),
    pack(
        "swe",
        "sv",
        4_167_034,
        "f7304988d41f833efebcc2d529df54b1903ecebbc3da1faabd19a0fddd4fe586",
    ),
];

impl Pack {
    /// A language Settings can add. Codes come only from this list.
    pub(crate) fn addable(code: &str) -> Option<&'static Self> {
        PACKS.iter().find(|pack| pack.code == code && !pack.bundled)
    }

    pub(crate) fn file_name(&self) -> String {
        format!("{}.traineddata", self.code)
    }

    pub(crate) fn url(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/{COMMIT}/{}",
            self.file_name()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn bundled_packs_are_the_pinned_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/tessdata");
        let mut shipped = crate::ingest::extract::ocr_languages(Some(&dir));
        shipped.sort();
        let bundled: Vec<&Pack> = PACKS.iter().filter(|pack| pack.bundled).collect();
        let codes: Vec<&str> = bundled.iter().map(|pack| pack.code).collect();
        assert_eq!(shipped, codes);
        for pack in bundled {
            let path = dir.join(pack.file_name());
            assert_eq!(
                std::fs::metadata(&path).unwrap().len(),
                pack.size,
                "{}",
                pack.code
            );
            crate::engine::download::verify_sha256_blocking(&path, pack.sha256).unwrap();
        }
    }

    #[test]
    fn only_the_listed_languages_download_and_from_the_pinned_commit() {
        let portuguese = Pack::addable("por").unwrap();
        assert_eq!(
            portuguese.url(),
            "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/87416418657359cb625c412a48b6e1d6d41c29bd/por.traineddata"
        );
        assert!(
            Pack::addable("eng").is_none(),
            "bundled packs are not added"
        );
        assert!(Pack::addable("../settings").is_none());
        assert!(Pack::addable("rus").is_none());
        for pack in &PACKS {
            assert_eq!(pack.sha256.len(), 64, "{}", pack.code);
            assert!(pack.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }
    }
}
