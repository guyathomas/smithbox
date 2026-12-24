use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::Mutex;
use sb_contract::Result;

/// Something that takes long to work out and is then kept.
pub(super) struct Cached<T> {
    value: OnceLock<T>,
    building: Mutex<()>,
}

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Self { value: OnceLock::new(), building: Mutex::default() }
    }
}

impl<T> Cached<T> {
    /// `None` until it is built. Never waits.
    pub fn get(&self) -> Option<&T> {
        self.value.get()
    }

    /// Builds it, or waits for the thread that does. `check` fails when the caller was cancelled. After an error the next call
    /// tries again.
    pub fn get_or_build(&self, check: &dyn Fn() -> Result<()>, build: impl FnOnce() -> Result<T>) -> Result<&T> {
        let _building = wait_for(&self.building, check)?;
        match self.value.get() {
            Some(value) => Ok(value),
            None => {
                let value = build()?;
                Ok(self.value.get_or_init(|| value))
            }
        }
    }
}

/// Locks it, unless `check` fails while it waits.
pub(super) fn wait_for<'a>(
    mutex: &'a Mutex<()>,
    check: &dyn Fn() -> Result<()>,
) -> Result<parking_lot::MutexGuard<'a, ()>> {
    loop {
        check()?;
        if let Some(guard) = mutex.try_lock_for(Duration::from_millis(100)) {
            return Ok(guard);
        }
    }
}
