# Tesseract traineddata

`eng.traineddata`, `spa.traineddata`, and `cat.traineddata` come from
[tesseract-ocr/tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast)
at commit `87416418657359cb625c412a48b6e1d6d41c29bd` and are licensed under
the Apache License 2.0. The license text is in `LICENSE` in this folder.

Rebost copies any of these files missing from the app-data tessdata folder
before it reads a file. Languages added in Settings download from the same
commit into that folder; `src-tauri/src/ingest/tessdata.rs` pins each file's
size and SHA-256. English data is also pulled in through the `xberg` crate
(`bundle-tessdata-eng`).
