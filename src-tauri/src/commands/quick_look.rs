//! The system Quick Look panel follows the main window's responder chain.
//! Only the selected row needs filesystem access, even in a 10,000-file Shelf.

use super::CmdResult;
use crate::core::{read_lock, Ctx};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, define_class, msg_send, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSEventType, NSResponder, NSWindow};
use objc2_foundation::{MainThreadMarker, NSNotification, NSURL};
use std::cell::{OnceCell, RefCell};
use std::sync::Arc;
use tokio::sync::oneshot;

#[link(name = "QuickLookUI", kind = "framework")]
extern "C" {}

struct Session {
    ctx: Arc<Ctx>,
    shelf: String,
    ids: Vec<String>,
    index: usize,
    url: Retained<NSURL>,
    closed: oneshot::Sender<CmdResult<String>>,
}

fn original(ctx: &Ctx, shelf: &str, id: &str) -> Option<Retained<NSURL>> {
    let library = read_lock(&ctx.library);
    let doc = library.document(shelf, id)?;
    let path = std::path::Path::new(&doc.path);
    if !path.is_file() || !library.allows_open_path(path) {
        return None;
    }
    NSURL::from_file_path(path)
}

define_class!(
    // SAFETY: NSResponder is subclassable and used only on the main thread.
    #[unsafe(super(NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Option<Session>>]
    #[name = "RebostPreviewResponder"]
    struct Preview;

    // SAFETY: These selectors and signatures follow QLPreviewPanelController,
    // QLPreviewPanelDataSource, QLPreviewPanelDelegate and NSWindowDelegate.
    impl Preview {
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn accepts(&self, _panel: &AnyObject) -> bool {
            self.ivars().borrow().is_some()
        }

        #[unsafe(method(beginPreviewPanelControl:))]
        fn begin(&self, panel: &AnyObject) {
            // SAFETY: AppKit hands us its shared panel. The responder outlives both assignments.
            unsafe {
                let _: () = msg_send![panel, setDelegate: self];
                let _: () = msg_send![panel, setDataSource: self];
            }
        }

        #[unsafe(method(endPreviewPanelControl:))]
        fn end(&self, panel: &AnyObject) {
            // SAFETY: Only the current controller receives this message.
            unsafe {
                let _: () = msg_send![panel, setDataSource: std::ptr::null::<AnyObject>()];
                let _: () = msg_send![panel, setDelegate: std::ptr::null::<AnyObject>()];
            }
            self.finish();
        }

        #[unsafe(method(windowWillClose:))]
        fn close(&self, _notification: &NSNotification) {
            self.finish();
        }

        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: &AnyObject) -> isize {
            isize::from(self.ivars().borrow().is_some())
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(&self, _panel: &AnyObject, _index: isize) -> Option<Retained<NSURL>> {
            self.ivars().borrow().as_ref().map(|session| session.url.clone())
        }

        #[unsafe(method(previewPanel:handleEvent:))]
        fn handle(&self, panel: &AnyObject, event: &NSEvent) -> bool {
            self.navigate(panel, event)
        }
    }
);

impl Preview {
    fn navigate(&self, panel: &AnyObject, event: &NSEvent) -> bool {
        if event.r#type() != NSEventType::KeyDown {
            return false;
        }
        let delta = match event.keyCode() {
            123 | 126 => -1,
            124 | 125 => 1,
            _ => return false,
        };
        {
            let mut active = self.ivars().borrow_mut();
            let Some(session) = active.as_mut() else {
                return false;
            };
            let index = session.index.saturating_add_signed(delta);
            let Some(id) = session.ids.get(index) else {
                return true;
            };
            let Some(url) = original(&session.ctx, &session.shelf, id) else {
                objc2_app_kit::NSBeep();
                return true;
            };
            session.index = index;
            session.url = url;
        }
        // SAFETY: Reload after releasing the session borrow. The panel calls its data source synchronously.
        unsafe {
            let _: () = msg_send![panel, reloadData];
        }
        true
    }

    fn finish(&self) {
        if let Some(session) = self.ivars().take() {
            let _ = session.closed.send(Ok(session.ids[session.index].clone()));
        }
    }
}

thread_local! {
    static PREVIEW: OnceCell<Retained<Preview>> = const { OnceCell::new() };
}

#[tauri::command]
pub async fn quick_look(
    window: tauri::WebviewWindow,
    ctx: tauri::State<'_, Arc<Ctx>>,
    shelf_id: String,
    ids: Vec<String>,
    index: usize,
) -> CmdResult<String> {
    super::require_id(&shelf_id)?;
    let ctx = ctx.inner().clone();
    let (closed, result) = oneshot::channel();
    let host = window.clone();
    window
        .run_on_main_thread(move || {
            let Some(url) = ids.get(index).and_then(|id| original(&ctx, &shelf_id, id)) else {
                let _ = closed.send(Err("errors.notAvailable".into()));
                return;
            };
            let Ok(ptr) = host.ns_window() else { return };
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // SAFETY: Tauri owns the NSWindow throughout this main-thread call.
            // AppKit has one shared panel. Keep its non-retained responder alive for the life of the window.
            PREVIEW.with(|cell| unsafe {
                let preview = cell.get_or_init(|| {
                    let this = Preview::alloc(mtm).set_ivars(RefCell::new(None));
                    let responder: Retained<Preview> = msg_send![super(this), init];
                    let host = &*ptr.cast::<NSWindow>();
                    responder.setNextResponder(host.nextResponder().as_deref());
                    host.setNextResponder(Some(&responder));
                    responder
                });
                preview.finish();
                *preview.ivars().borrow_mut() = Some(Session {
                    ctx,
                    shelf: shelf_id,
                    ids,
                    index,
                    url,
                    closed,
                });
                let panel: Retained<NSWindow> =
                    msg_send![class!(QLPreviewPanel), sharedPreviewPanel];
                let _: () = msg_send![&*panel, updateController];
                panel.makeKeyAndOrderFront(None);
                let _: () = msg_send![&*panel, reloadData];
            });
        })
        .map_err(super::friendly)?;
    result.await.map_err(super::friendly)?
}
