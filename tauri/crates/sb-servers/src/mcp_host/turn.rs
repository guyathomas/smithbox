//! How long a call waits for the project, and whether it may still do something when its turn comes (`McpMainThread.cs`).

use std::time::Instant;

use parking_lot::Mutex;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::tool::{ToolError, ToolResult};

/// Shared by the thread that runs a tool, which can't stop waiting for the project, and the handler, which can. Once the
/// client has been told that nothing was done, nothing may be done any more.
pub(super) struct Turn {
    /// The client doesn't want the answer any more.
    cancelled: CancellationToken,
    /// The server that was asked is off.
    stopped: CancellationToken,
    state: Mutex<State>,
    changed: Notify,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Nobody waits: the tool has the project, or does something without it.
    Working,
    Waiting(Instant),
    GivenUp,
}

impl Turn {
    pub fn new(cancelled: CancellationToken, stopped: CancellationToken) -> Self {
        Self { cancelled, stopped, state: Mutex::new(State::Working), changed: Notify::new() }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.is_cancelled() || self.stopped.is_cancelled()
    }

    /// Before the project is asked for.
    pub fn wait(&self) -> ToolResult<()> {
        self.set(State::Waiting(Instant::now()))
    }

    /// Once the project is there. From now on the client waits for the tool.
    pub fn begin(&self) -> ToolResult<()> {
        self.set(State::Working)
    }

    fn set(&self, next: State) -> ToolResult<()> {
        let mut state = self.state.lock();
        if self.is_cancelled() {
            *state = State::GivenUp;
        }
        if *state == State::GivenUp {
            return Err(late());
        }
        *state = next;
        self.changed.notify_one();
        Ok(())
    }

    /// Also when the project couldn't be had.
    pub fn end(&self) {
        let mut state = self.state.lock();
        if *state != State::GivenUp {
            *state = State::Working;
            self.changed.notify_one();
        }
    }

    /// Ends when the call has waited longer than this, or for nobody, with what to tell the client.
    pub async fn given_up(&self, longest: std::time::Duration) -> ToolError {
        loop {
            let seen = *self.state.lock();
            let State::Waiting(since) = seen else {
                self.changed.notified().await;
                continue;
            };
            tokio::select! {
                () = self.changed.notified() => continue,
                () = tokio::time::sleep_until((since + longest).into()) => {}
                () = self.cancelled.cancelled() => {}
                () = self.stopped.cancelled() => {}
            }
            let mut state = self.state.lock();
            if *state == seen {
                *state = State::GivenUp;
                return late();
            }
        }
    }
}

fn late() -> ToolError {
    ToolError::new("Smithbox did not respond in time. It may be busy (loading, saving or showing a dialog). Try again.")
}
