//! The way from the page to the registry: `ui/src/lib/api/tauri.ts` is the other end.

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{Answer, AppError, Call, Event, EventSink, Host, Result, TaskId};
use tauri::ipc::{Channel, Response};
use tauri::State;

#[tauri::command]
pub async fn call(
    host: State<'_, Arc<Host>>,
    page: State<'_, Arc<Page>>,
    owner: Option<PageId>,
    call: Call,
) -> Result<Response> {
    let opening = owner.map(|owner| (page.inner().clone(), owner));
    answer(&host, call, opening).await?.into_json().map(Response::new)
}

/// Its result comes as an `ArrayBuffer`, without a detour through JSON.
#[tauri::command]
pub async fn bytes(host: State<'_, Arc<Host>>, call: Call) -> Result<Response> {
    answer(&host, call, None).await?.into_bytes().map(Response::new)
}

/// Commands wait for locks and compute, so they don't run on the threads that serve the page.
async fn answer(host: &Arc<Host>, call: Call, opening: Option<(Arc<Page>, PageId)>) -> Result<Answer> {
    let host = host.clone();
    let answer = tauri::async_runtime::spawn_blocking(move || dispatch(&host, call, opening)).await;
    answer.unwrap_or_else(|error| Err(AppError::internal(error.to_string())))
}

fn dispatch(host: &Arc<Host>, call: Call, opening: Option<(Arc<Page>, PageId)>) -> Result<Answer> {
    if !call.name.ends_with("/viewport/open") {
        return host.call(call);
    }
    // The bytes endpoint cannot deliver the task id. Refuse it before a viewport is allocated.
    let (page, owner) = opening.ok_or_else(|| AppError::invalid("A viewport must be opened by its page with call"))?;
    page.start_viewport(host, owner, call)
}

type PageId = [u32; 2];

#[derive(Default)]
struct Documents {
    current: Option<PageId>,
    // A delayed subscription from a replaced webview must never take its successor's channel.
    retired: HashSet<PageId>,
}

/// The page that is shown. After a reload it calls `events` again, which replaces the old channel.
#[derive(Default)]
pub struct Page {
    channel: Mutex<Option<Channel<Event>>>,
    documents: Mutex<Documents>,
}

impl Page {
    fn start_viewport(&self, host: &Arc<Host>, owner: PageId, call: Call) -> Result<Answer> {
        // Serialize only the issue of the task id with page replacement. The task itself runs on a worker.
        let mut documents = self.documents.lock();
        if *documents.current.get_or_insert(owner) != owner {
            return Err(AppError::cancelled());
        }
        host.call(call)
    }

    fn replace(&self, host: &Host, owner: PageId, channel: Channel<Event>) -> Result<Option<TaskId>> {
        // Take the document lock first, as when starting a task that emits an event.
        let mut documents = self.documents.lock();
        if documents.retired.contains(&owner) {
            return Err(AppError::cancelled());
        }
        let replaced = documents.current.replace(owner).filter(|old| *old != owner).map(|old| {
            documents.retired.insert(old);
            host.shared.tasks().last_issued()
        });
        let previous = self.channel.lock().replace(channel);
        drop(documents);
        // Tauri channels can run a callback on drop.
        drop(previous);
        Ok(replaced)
    }
}

impl EventSink for Page {
    fn send(&self, event: &Event) {
        let channel = self.channel.lock().clone();
        if let Some(channel) = channel {
            // It fails while the page is reloading; the new page asks for everything anyway
            let _ = channel.send(event.clone());
        }
    }
}

#[tauri::command]
pub async fn events(
    host: State<'_, Arc<Host>>,
    page: State<'_, Arc<Page>>,
    owner: PageId,
    channel: Channel<Event>,
) -> Result<()> {
    if let Some(through) = page.replace(&host, owner, channel)? {
        let host = host.inner().clone();
        tauri::async_runtime::spawn_blocking(move || headless::release_desktop_viewports(&host, through))
            .await
            .map_err(|error| AppError::internal(error.to_string()))?;
    }
    Ok(())
}

#[test]
fn viewport_tasks_belong_to_one_desktop_page_across_reconnects() {
    use sb_contract::{ErrorCode, Registry, Shared};

    let mut registry = Registry::default();
    registry.module("app/page", |r| r.task("test/viewport/open", |_, (): ()| Ok(())));
    let host = Host::new(Shared::default(), registry);
    let project = Some(host.add_project(|_| Ok(())).unwrap());
    let page = Arc::new(Page::default());
    let call = Call { name: "test/viewport/open".to_owned(), project, args: serde_json::Value::Null };
    let open = |owner| {
        let id = dispatch(&host, call.clone(), Some((page.clone(), owner)))?.into_json()?;
        Ok::<TaskId, AppError>(serde_json::from_str(&id).unwrap())
    };
    assert_eq!(dispatch(&host, call.clone(), None).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(host.shared.tasks().last_issued(), TaskId(0));
    let (first, next) = ([1, 2], [3, 4]);
    let events = |owner| page.replace(&host, owner, Channel::new(|_| Ok(())));
    // An early open can precede the first subscription. Reconnecting that same page keeps it too.
    let task = open(first).unwrap();
    assert_eq!(events(first).unwrap(), None);
    assert_eq!(events(first).unwrap(), None);
    host.shared.tasks().wait(task).unwrap();
    let (send, received) = std::sync::mpsc::channel();
    let weak = Arc::downgrade(&page);
    let channel = Channel::new(move |_| {
        let active = weak.upgrade().unwrap();
        assert!(active.channel.try_lock().is_some());
        send.send(()).unwrap();
        Ok(())
    });
    assert_eq!(page.replace(&host, next, channel).unwrap(), Some(task));
    assert_eq!(events(first).unwrap_err().code, ErrorCode::Cancelled);
    page.send(&Event::CloseRequested);
    received.try_recv().unwrap();
    assert_eq!(open(first).unwrap_err().code, ErrorCode::Cancelled);
    let fresh = open(next).unwrap();
    assert!(fresh > task);
    host.shared.tasks().wait(fresh).unwrap();
}
