//! One process may own a Rebost library. The lock lives in app data so a
//! second copy of the app cannot open the same files. That copy asks the
//! existing window to come forward instead of starting ingest and the AI.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

/// Exclusive lock in the app-data directory. Held for the process lifetime.
pub const LOCK_NAME: &str = "instance.lock";
const INBOX: &str = "open-requests";
const RELAUNCH_NAME: &str = "instance.relaunch";
const MAIN_WINDOW: &str = "main";
const RELAUNCH_WAIT: Duration = Duration::from_secs(15);

/// Why a library lock could not be taken.
#[derive(Debug)]
pub enum AcquireError {
    Busy,
    Io(io::Error),
}

impl std::fmt::Display for AcquireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => write!(f, "Rebost is already open"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for AcquireError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Busy => None,
            Self::Io(error) => Some(error),
        }
    }
}

/// Guard that holds the exclusive library lock until dropped.
pub struct InstanceLock {
    file: Mutex<File>,
    data_dir: PathBuf,
}

impl InstanceLock {
    /// App-data directory this lock belongs to.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let file = self
            .file
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = file.unlock();
    }
}

/// Take the library lock, waiting if this process was started by a relaunch.
pub fn acquire_for_launch(data_dir: &Path) -> Result<InstanceLock, AcquireError> {
    let relaunch = data_dir.join(RELAUNCH_NAME).is_file();
    let wait = if relaunch {
        RELAUNCH_WAIT
    } else {
        Duration::ZERO
    };
    let lock = acquire(data_dir, wait)?;
    let _ = std::fs::remove_file(data_dir.join(RELAUNCH_NAME));
    Ok(lock)
}

/// Non-blocking acquire. Used by seed and tests.
pub fn try_acquire(data_dir: &Path) -> Result<InstanceLock, AcquireError> {
    acquire(data_dir, Duration::ZERO)
}

fn acquire(data_dir: &Path, wait: Duration) -> Result<InstanceLock, AcquireError> {
    std::fs::create_dir_all(data_dir).map_err(AcquireError::Io)?;
    let path = data_dir.join(LOCK_NAME);
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(AcquireError::Io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => {
                return Ok(InstanceLock {
                    file: Mutex::new(file),
                    data_dir: data_dir.to_path_buf(),
                });
            }
            Err(TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Err(AcquireError::Busy);
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::Error(error)) => return Err(AcquireError::Io(error)),
        }
    }
}

/// Next launch waits for this process to exit before taking the lock.
pub fn mark_relaunch(data_dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(data_dir.join(RELAUNCH_NAME), b"")
}

/// Windows and Linux pass local paths, including document-portal paths,
/// as separate arguments. macOS sends file URLs in RunEvent::Opened.
pub fn launch_files() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .filter(|s| !s.to_string_lossy().starts_with('-'))
        .filter_map(|s| std::path::absolute(s).ok())
        .collect()
}

#[derive(Serialize, Deserialize)]
struct Request {
    sent: SystemTime,
    token: Option<String>,
    files: Vec<PathBuf>,
}

/// One atomic rename per launch. Notifications may coalesce, but requests never overwrite each other.
pub fn request_focus(data_dir: &Path, files: Vec<PathBuf>) -> io::Result<()> {
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .iter()
        .find_map(|name| std::env::var(name).ok());
    deliver(
        data_dir,
        Request {
            sent: SystemTime::now(),
            token,
            files,
        },
    )
}

fn deliver(data_dir: &Path, request: Request) -> io::Result<()> {
    let inbox = data_dir.join(INBOX);
    std::fs::create_dir_all(&inbox)?;
    let tmp = inbox.join(uuid::Uuid::new_v4().to_string());
    std::fs::write(&tmp, serde_json::to_vec(&request)?)?;
    std::fs::rename(&tmp, tmp.with_extension("json"))
}

fn clean_token(token: &str) -> Option<&str> {
    let token = token.trim();
    let valid =
        !token.is_empty() && token.len() <= 512 && token.chars().all(|c| c.is_ascii_graphic());
    valid.then_some(token)
}

fn drain(inbox: &Path, since: SystemTime) -> Vec<Request> {
    let mut requests = Vec::new();
    let Ok(files) = std::fs::read_dir(inbox) else {
        return requests;
    };
    for entry in files.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json")
            || !entry.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        // A notification can race the initial drain. Only one reader owns the request.
        if std::fs::remove_file(&path).is_err() {
            continue;
        }
        if let Ok(request) = serde_json::from_slice::<Request>(&bytes) {
            if request.sent >= since {
                requests.push(request)
            }
        }
    }
    requests.sort_by_key(|r| r.sent);
    requests
}

fn listen(
    data_dir: &Path,
    since: SystemTime,
    receive: impl Fn(Request) + Send + Sync + 'static,
) -> notify::Result<RecommendedWatcher> {
    let inbox = data_dir.join(INBOX);
    std::fs::create_dir_all(&inbox)?;
    let collect = std::sync::Arc::new({
        let inbox = inbox.clone();
        move || {
            for request in drain(&inbox, since) {
                receive(request)
            }
        }
    });
    let wake = collect.clone();
    let mut watcher =
        notify::recommended_watcher(move |event: notify::Result<Event>| match event {
            Ok(Event {
                kind: EventKind::Access(_) | EventKind::Remove(_),
                ..
            }) => {}
            Ok(_) => wake(),
            Err(error) => log::warn!("open request: {error}"),
        })?;
    watcher.watch(&inbox, RecursiveMode::NonRecursive)?;
    collect();
    Ok(watcher)
}

/// The UI can subscribe after launch. Keep the selected files until the person
/// chooses a destination or cancels the preview.
#[derive(Default)]
pub struct OpenFiles(Mutex<Vec<PathBuf>>);

impl OpenFiles {
    pub fn new(files: Vec<PathBuf>) -> Self {
        let open = Self::default();
        open.offer(files);
        open
    }
    fn offer(&self, files: Vec<PathBuf>) -> bool {
        let mut pending = crate::core::mutex_lock(&self.0);
        let before = pending.len();
        let mut seen: HashSet<_> = pending.iter().cloned().collect();
        pending.extend(files.into_iter().filter(|path| {
            crate::shelf::is_shelf_document(path) && path.is_file() && seen.insert(path.clone())
        }));
        pending.len() != before
    }
    fn take(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        let files: HashSet<_> = files.iter().collect();
        let mut selected = Vec::new();
        crate::core::mutex_lock(&self.0).retain(|path| {
            if !files.contains(path) {
                return true;
            }
            selected.push(path.clone());
            false
        });
        selected
    }
}

#[tauri::command]
pub fn open_files_pending(open: State<'_, OpenFiles>) -> Vec<PathBuf> {
    crate::core::mutex_lock(&open.0).clone()
}

#[tauri::command]
pub fn open_files_resolve(
    open: State<'_, OpenFiles>,
    pending: State<'_, crate::commands::PendingImports>,
    paths: Vec<PathBuf>,
    accept: bool,
) -> Vec<PathBuf> {
    let files = open.take(&paths);
    if !accept {
        return Vec::new();
    }
    pending.admit(files.iter().cloned());
    files
}

pub fn receive_files(app: &AppHandle, files: Vec<PathBuf>, token: Option<&str>) {
    if app.state::<OpenFiles>().offer(files) {
        let _ = app.emit_to(MAIN_WINDOW, "rebost://open-files", ());
    }
    focus_main_with(app, token.and_then(clean_token));
}

pub fn listen_for_launches(app: &AppHandle, since: SystemTime) {
    let handle = app.clone();
    let lock = app.state::<InstanceLock>();
    match listen(lock.data_dir(), since, move |request| {
        let main = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            receive_files(&main, request.files, request.token.as_deref())
        });
    }) {
        Ok(watcher) => {
            app.manage(Mutex::new(watcher));
        }
        Err(error) => log::error!("listen for launches: {error}"),
    }
}

/// Unminimize, show, and focus the main window.
pub fn focus_main(app: &AppHandle) {
    focus_main_with(app, None);
}

/// [`focus_main`] with the activation token of the launch that asked.
pub fn focus_main_with(app: &AppHandle, token: Option<&str>) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.show();
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        #[cfg(target_os = "linux")]
        if let (Some(token), Ok(gtk_window)) = (token, window.gtk_window()) {
            // GTK hands the token to xdg-activation (Wayland) or uses it as
            // the startup id and timestamp (X11).
            use gtk::prelude::GtkWindowExt;
            gtk_window.set_startup_id(token);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = token;
        let _ = window.set_focus();
        // Hyprland and sway ignore a raise without a token; ask them directly.
        #[cfg(target_os = "linux")]
        let _ = thread::Builder::new()
            .name("rebost-raise".into())
            .spawn(crate::compositor::focus_own_window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_fails_while_the_first_is_held() {
        let dir = tempfile::tempdir().unwrap();
        let first = try_acquire(dir.path()).unwrap();
        let start = Instant::now();
        assert!(matches!(try_acquire(dir.path()), Err(AcquireError::Busy)));
        assert!(start.elapsed() < Duration::from_millis(200));
        drop(first);
        assert!(try_acquire(dir.path()).is_ok());
    }

    #[test]
    fn desktop_handlers_only_offer_readable_formats() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.linux.conf.json")).unwrap();
        let handlers = config["bundle"]["fileAssociations"].as_array().unwrap();
        let desktop = include_str!("../../packaging/flatpak/ai.rebost.Rebost.desktop");
        let windows = include_str!("../windows/installer-hooks.nsh");
        let mut advertised = std::collections::BTreeSet::new();
        for handler in handlers {
            let mime = handler["mimeType"].as_str().unwrap();
            assert!(desktop.contains(&format!("{mime};")), "{mime}");
            for ext in handler["ext"].as_array().unwrap() {
                let ext = ext.as_str().unwrap();
                assert!(windows.contains(&format!("\".{ext}\"")), "{ext}");
                advertised.insert(ext);
            }
        }
        let supported = crate::ingest::extract::supported_extensions()
            .iter()
            .map(String::as_str)
            .chain(crate::voice::AUDIO_EXTENSIONS.iter().copied())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(advertised, supported);
        let mac: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.macos.conf.json")).unwrap();
        let open = &mac["bundle"]["fileAssociations"][0];
        let formats = open["ext"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ext| ext.as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(formats, supported);
        assert_eq!(open["rank"], "Alternate");
        assert!(desktop.contains("Exec=rebost %F"));
        let native = include_str!("../linux/rebost.desktop");
        assert!(native.contains("Exec={{exec}}{{exec_arg}}"));
        assert!(native.contains("MimeType={{mime_type}};"));
        assert!(
            windows.contains(r#"\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'"#)
        );
        assert!(!windows.contains("UserChoice"));
    }

    #[test]
    fn leftover_lock_file_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(LOCK_NAME), b"").unwrap();
        assert!(try_acquire(dir.path()).is_ok());
    }

    #[test]
    fn two_libraries_do_not_share_a_lock() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        let _a = try_acquire(one.path()).unwrap();
        assert!(try_acquire(two.path()).is_ok());
    }

    #[test]
    fn starts_with_pending_files_and_wakes_for_two_rapid_launches() {
        let dir = tempfile::tempdir().unwrap();
        request_focus(dir.path(), vec!["old.pdf".into()]).unwrap();
        let since = SystemTime::now();
        let a = dir.path().join("uno y dos.pdf");
        let b = dir.path().join("acta miércoles.mp3");
        std::fs::write(&a, "pdf").unwrap();
        std::fs::write(&b, "audio").unwrap();
        let cold = OpenFiles::new(vec![a.clone(), a.clone(), dir.path().to_owned(), b.clone()]);
        assert_eq!(
            cold.take(&[a.clone(), b.clone()]),
            vec![a.clone(), b.clone()]
        );
        request_focus(dir.path(), vec![a.clone()]).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let _watch = listen(dir.path(), since, move |r| {
            let _ = tx.send(r.files);
        })
        .unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            vec![a.clone()]
        );
        request_focus(dir.path(), vec![b.clone()]).unwrap();
        request_focus(dir.path(), vec![a.clone()]).unwrap();
        let pending = OpenFiles::default();
        for _ in 0..2 {
            assert!(pending.offer(rx.recv_timeout(Duration::from_secs(5)).unwrap()));
        }
        assert!(pending.take(&[dir.path().join("other.pdf")]).is_empty());
        assert_eq!(pending.take(std::slice::from_ref(&a)), vec![a]);
        assert_eq!(pending.take(std::slice::from_ref(&b)), vec![b]);
        assert!(drain(&dir.path().join(INBOX), since).is_empty());
    }

    #[test]
    fn only_valid_wayland_tokens_are_forwarded() {
        assert_eq!(
            clean_token(" gnome-shell/Rebost/1234-0-host_TIME5678 "),
            Some("gnome-shell/Rebost/1234-0-host_TIME5678")
        );
        assert_eq!(clean_token("bad token\n"), None);
        assert_eq!(clean_token(""), None);
    }

    #[test]
    fn relaunch_waits_until_the_lock_is_free() {
        let dir = tempfile::tempdir().unwrap();
        let first = try_acquire(dir.path()).unwrap();
        mark_relaunch(dir.path()).unwrap();
        let data = dir.path().to_path_buf();
        let waiter = thread::spawn(move || acquire_for_launch(&data));
        thread::sleep(Duration::from_millis(80));
        drop(first);
        waiter
            .join()
            .expect("relaunch waiter")
            .expect("lock after relaunch");
        assert!(!dir.path().join(RELAUNCH_NAME).exists());
    }
}
