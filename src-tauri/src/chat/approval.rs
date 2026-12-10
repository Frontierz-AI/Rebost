//! A model cannot send local context over the network, or change files,
//! without the user reviewing the exact request.

use crate::core::{mutex_lock, Ctx};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};
use tokio::sync::oneshot;

fn pending() -> &'static Mutex<HashMap<String, oneshot::Sender<bool>>> {
    static PENDING: OnceLock<Mutex<HashMap<String, oneshot::Sender<bool>>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn resolve(id: &str, allowed: bool) {
    if let Some(sender) = mutex_lock(pending()).remove(id) {
        let _ = sender.send(allowed);
    }
}

/// Show `review` (an object with a `kind`) to the user and wait for an
/// answer. `permitted` is checked before asking and again after the answer,
/// so a setting turned off meanwhile still wins.
pub(super) async fn request(
    ctx: &Ctx,
    thread_id: &str,
    mut review: Value,
    permitted: impl Fn() -> bool,
    cancel: &AtomicBool,
) -> bool {
    if !permitted() {
        return false;
    }
    let id = crate::ids::message_id();
    let (sender, receiver) = oneshot::channel();
    mutex_lock(pending()).insert(id.clone(), sender);
    review["id"] = id.clone().into();
    review["threadId"] = thread_id.into();
    ctx.events.emit("rebost://approval", review);
    let allowed = tokio::select! {
        biased;
        _ = crate::engine::wait_if_cancelled(cancel) => false,
        result = receiver => result.unwrap_or(false),
    };
    mutex_lock(pending()).remove(&id);
    ctx.events.emit(
        "rebost://approval",
        serde_json::json!({ "id": id, "threadId": thread_id, "resolved": true }),
    );
    allowed && permitted()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::read_lock;
    use std::sync::Arc;
    #[derive(Default)]
    struct Record(Mutex<Vec<serde_json::Value>>);
    impl crate::core::Events for Record {
        fn emit(&self, name: &str, value: serde_json::Value) {
            if name == "rebost://approval" {
                mutex_lock(&self.0).push(value);
            }
        }
    }
    fn fixture() -> (tempfile::TempDir, Arc<Ctx>, Arc<Record>) {
        let dir = tempfile::tempdir().unwrap();
        let events = Arc::new(Record::default());
        let ctx = Ctx::new(
            crate::paths::Paths::new(dir.path().join("data")),
            events.clone(),
            Default::default(),
        )
        .unwrap();
        (dir, ctx, events)
    }
    fn web(value: &str) -> Value {
        serde_json::json!({ "kind": "web", "action": "read_web_page", "value": value })
    }
    #[tokio::test]
    async fn offline_setting_never_offers_an_outbound_request() {
        let (_dir, ctx, events) = fixture();
        let online = || read_lock(&ctx.settings).allow_online_research;
        assert!(
            !request(
                &ctx,
                "t",
                web("private phrase"),
                online,
                &AtomicBool::new(false)
            )
            .await
        );
        assert!(mutex_lock(&events.0).is_empty());
    }
    #[tokio::test]
    async fn exact_payload_is_reviewed_and_revocation_is_respected() {
        let (_dir, ctx, events) = fixture();
        crate::core::write_lock(&ctx.settings).allow_online_research = true;
        let task_ctx = ctx.clone();
        let task = tokio::spawn(async move {
            let online = || read_lock(&task_ctx.settings).allow_online_research;
            request(
                &task_ctx,
                "t",
                web("https://example.com/private?secret=123"),
                online,
                &AtomicBool::new(false),
            )
            .await
        });
        let id = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let event = mutex_lock(&events.0).first().cloned();
                if let Some(event) = event {
                    assert_eq!(event["value"], "https://example.com/private?secret=123");
                    assert_eq!(event["kind"], "web");
                    break event["id"].as_str().unwrap().to_string();
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(!task.is_finished());
        crate::core::write_lock(&ctx.settings).allow_online_research = false;
        resolve(&id, true);
        assert!(!task.await.unwrap());
        assert!(mutex_lock(&events.0).last().unwrap()["resolved"]
            .as_bool()
            .unwrap());
    }
}
