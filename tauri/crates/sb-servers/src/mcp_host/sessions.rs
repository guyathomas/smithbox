//! How many sessions there can be. A client that goes away without a word leaves its own behind, for as long as it could
//! come back.

use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::Mutex;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::session::{SessionId, SessionManager};

pub(super) struct Sessions {
    pub manager: Arc<LocalSessionManager>,
    /// How many answers are on their way to each. The one that was used last is at the end.
    used: Mutex<IndexMap<SessionId, usize>>,
}

impl Sessions {
    pub fn new(manager: LocalSessionManager) -> Arc<Self> {
        Arc::new(Self { manager: manager.into(), used: Mutex::default() })
    }

    /// Notes that a session is used, until the result is dropped. A new one takes the place of the one that wasn't used for
    /// the longest time when there are more than `most`.
    pub async fn using(self: &Arc<Self>, id: SessionId, most: usize) -> Using {
        let using = Using { sessions: self.clone(), id };
        let surplus = {
            let mut used = self.used.lock();
            let answers = used.shift_remove(&using.id).unwrap_or_default();
            used.insert(using.id.clone(), answers + 1);
            let idle = used.values().position(|answers| *answers == 0).filter(|_| used.len() > most);
            idle.and_then(|index| used.shift_remove_index(index))
        };
        if let Some((id, _)) = surplus {
            // It may have ended by itself
            let _ = self.manager.close_session(&id).await;
        }
        using
    }

    pub fn forget(&self, id: &str) {
        self.used.lock().shift_remove(id);
    }
}

pub(super) struct Using {
    sessions: Arc<Sessions>,
    id: SessionId,
}

impl Drop for Using {
    fn drop(&mut self) {
        let mut used = self.sessions.used.lock();
        if let Some(answers) = used.shift_remove(&self.id) {
            used.insert(self.id.clone(), answers.saturating_sub(1));
        }
    }
}
