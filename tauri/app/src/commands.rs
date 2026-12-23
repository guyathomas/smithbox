//! The way from the page to the registry: `ui/src/lib/api/tauri.ts` is the other end.

use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{Answer, AppError, Call, Event, EventSink, Host, Result};
use tauri::ipc::{Channel, Response};
use tauri::State;

#[tauri::command]
pub async fn call(host: State<'_, Arc<Host>>, call: Call) -> Result<Response> {
    answer(&host, call).await?.into_json().map(Response::new)
}

/// Its result comes as an `ArrayBuffer`, without a detour through JSON.
#[tauri::command]
pub async fn bytes(host: State<'_, Arc<Host>>, call: Call) -> Result<Response> {
    answer(&host, call).await?.into_bytes().map(Response::new)
}

/// Commands wait for locks and compute, so they don't run on the threads that serve the page.
async fn answer(host: &Arc<Host>, call: Call) -> Result<Answer> {
    let host = host.clone();
    let answer = tauri::async_runtime::spawn_blocking(move || host.call(call)).await;
    answer.unwrap_or_else(|error| Err(AppError::internal(error.to_string())))
}

/// The page that is shown. After a reload it calls `events` again, which replaces the old channel.
#[derive(Default)]
pub struct Page(Mutex<Option<Channel<Event>>>);

impl EventSink for Page {
    fn send(&self, event: &Event) {
        if let Some(channel) = &*self.0.lock() {
            // It fails while the page is reloading; the new page asks for everything anyway
            let _ = channel.send(event.clone());
        }
    }
}

#[tauri::command]
pub fn events(page: State<'_, Arc<Page>>, channel: Channel<Event>) {
    *page.0.lock() = Some(channel);
}
