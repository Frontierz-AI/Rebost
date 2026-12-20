//! Tauri commands: thin adapters between the webview and the core.
//! Heavy work stays in core modules; the UI translates error codes.

mod chat;
mod images;
mod model;
mod ocr;
#[cfg(target_os = "macos")]
pub mod quick_look;
mod recipes;
mod settings;
mod shelves;
mod voice;

pub use chat::*;
pub use images::*;
pub use model::*;
pub use ocr::*;
pub use recipes::*;
pub use settings::*;
pub use shelves::*;
pub use voice::*;

pub(crate) type CmdResult<T> = Result<T, String>;

pub(crate) fn require_id(id: &str) -> CmdResult<()> {
    crate::ids::require_safe_id(id).map_err(friendly)
}

pub(crate) fn require_optional_id(id: Option<&str>) -> CmdResult<()> {
    match id {
        Some(id) => require_id(id),
        None => Ok(()),
    }
}

pub(crate) fn friendly<E: std::fmt::Display>(error: E) -> String {
    let text = error.to_string();
    log::error!("command error: {text}");
    crate::errors::code(&text).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_id_rejects_path_traversal() {
        assert!(require_id("s_ab12").is_ok());
        assert!(require_id("../etc").is_err());
        assert!(require_id("a/b").is_err());
        assert_eq!(require_optional_id(None), Ok(()));
        assert!(require_optional_id(Some("..")).is_err());
    }
}
