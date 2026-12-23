use std::cell::Cell;

thread_local! {
    static AUTOMATIC: Cell<bool> = const { Cell::new(false) };
}

/// Runs a save that the user didn't ask for. What watches the files being written may then keep quiet about what it has
/// said before.
///
/// The mark is one of this thread. A save that goes on in another thread takes [`is_automatic_save`] there and runs in this
/// again when it was set.
pub fn automatic_save<R>(run: impl FnOnce() -> R) -> R {
    struct Outer(bool);
    // Also after a panic, as the thread that saves by itself goes on
    impl Drop for Outer {
        fn drop(&mut self) {
            AUTOMATIC.set(self.0);
        }
    }
    let _outer = Outer(AUTOMATIC.replace(true));
    run()
}

/// Whether this thread is inside [`automatic_save`].
pub fn is_automatic_save() -> bool {
    AUTOMATIC.get()
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;
    use std::thread;

    use super::*;

    #[test]
    fn the_mark_ends_with_the_save() {
        assert!(!is_automatic_save());
        assert!(automatic_save(is_automatic_save));
        assert!(!is_automatic_save());

        assert!(automatic_save(|| {
            automatic_save(|| ());
            is_automatic_save()
        }));
        assert!(!automatic_save(|| thread::spawn(is_automatic_save).join().unwrap()));

        assert!(catch_unwind(|| automatic_save(|| panic!("a save that panics"))).is_err());
        assert!(!is_automatic_save());
    }
}
