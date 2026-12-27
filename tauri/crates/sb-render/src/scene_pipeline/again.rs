use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

type Wake = Box<dyn Fn() + Send + Sync>;

/// Asks for one more picture although nothing was changed, as while the exposure still moves
#[derive(Clone, Default)]
pub struct Again {
    asked: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<Wake>>>,
}

impl Again {
    /// From any thread, also after the picture was drawn
    pub fn ask(&self) {
        self.asked.store(true, Ordering::Release);
        if let Some(wake) = &*self.wake.lock() {
            wake();
        }
    }

    /// Whether it was asked since the last call
    pub fn take(&self) -> bool {
        self.asked.swap(false, Ordering::AcqRel)
    }

    /// Called whenever it is asked. It mustn't wait.
    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        *self.wake.lock() = Some(Box::new(wake));
    }
}
