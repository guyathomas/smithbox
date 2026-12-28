//! The single steps of a save. In tests each can be made to fail, or the program to end there.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

/// Makes a new file and returns when it is on the disk, not only in memory: a rename could otherwise get there first, and
/// a power cut leave an empty file.
pub fn write_new(file: &mut File, data: &[u8]) -> io::Result<()> {
    if let Err(error) = fault::step() {
        let _ = file.write_all(&data[..data.len() / 2]);
        return Err(error);
    }
    file.write_all(data)?;
    file.sync_all()
}

/// As [`write_new`], with the contents and the time of another file.
pub fn copy_new(from: &Path, file: &mut File) -> io::Result<()> {
    let mut source = File::open(from)?;
    fault::step()?;
    let expected = source.metadata()?;
    if io::copy(&mut source, file)? != expected.len() {
        return Err(io::Error::other("The file changed while it was copied"));
    }
    // Not every network drive can
    let _ = expected.modified().and_then(|time| file.set_modified(time));
    file.sync_all()
}

/// A sharing violation can give another writer time to change either path.
pub fn replace_if(from: &Path, to: &Path, overwrite: bool, check: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let publish = || if overwrite { fs::rename(from, to) } else { sb_settings::settings::move_exclusive(from, to) };
    // A virus scanner opens files that were just written, for a moment
    for wait in [10, 20, 50, 100, 200, 400] {
        fault::step()?;
        #[cfg(test)]
        fault::before_replace(to);
        check()?;
        match publish() {
            Err(error) if is_in_use(&error) => std::thread::sleep(Duration::from_millis(wait)),
            result => return result,
        }
    }
    check()?;
    publish()
}

pub fn remove(path: &Path) -> io::Result<()> {
    fault::step()?;
    fs::remove_file(path)
}

/// Waits a moment for a file that is in use. Windows also refuses one that is just being removed, and then it is missing.
pub fn open(path: &Path) -> io::Result<File> {
    for wait in [5, 10, 20, 50, 100, 200] {
        match File::open(path) {
            Err(error) if is_in_use(&error) => std::thread::sleep(Duration::from_millis(wait)),
            result => return result,
        }
    }
    File::open(path)
}

/// Another program has the file open. Windows also says "access denied" for that, as it does for a read-only file.
pub fn is_in_use(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Makes the renames in a folder last. Windows does so by itself.
pub fn sync_folder(folder: &Path) {
    if cfg!(unix) {
        if let Err(error) = File::open(folder).and_then(|folder| folder.sync_all()) {
            tracing::debug!("Couldn't sync {}: {error}", folder.display());
        }
    }
}

#[cfg(not(test))]
pub mod fault {
    pub fn step() -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
pub mod fault {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::path::Path;

    type OnReplace = Box<dyn FnMut(&Path)>;

    thread_local! {
        static BEFORE_REPLACE: RefCell<Option<OnReplace>> = const { RefCell::new(None) };
    }

    pub fn on_replace(hook: impl FnMut(&Path) + 'static) {
        BEFORE_REPLACE.with_borrow_mut(|slot| *slot = Some(Box::new(hook)));
    }

    pub fn before_replace(target: &Path) {
        BEFORE_REPLACE.with_borrow_mut(|slot| {
            if let Some(hook) = slot {
                hook(target);
            }
        });
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Fault {
        None,
        /// The step after so many fails.
        Error(usize),
        /// As if the program ended there: every later step fails too, so nothing is tidied up.
        End(usize),
    }

    thread_local! {
        static FAULT: Cell<Fault> = const { Cell::new(Fault::None) };
    }

    pub fn set(fault: Fault) {
        BEFORE_REPLACE.with_borrow_mut(|slot| *slot = None);
        FAULT.set(fault);
    }

    /// Whether the fault is still to come.
    pub fn is_ahead() -> bool {
        matches!(FAULT.get(), Fault::Error(_)) || matches!(FAULT.get(), Fault::End(n) if n > 0)
    }

    pub fn step() -> io::Result<()> {
        let (next, fails) = match FAULT.get() {
            Fault::None => (Fault::None, false),
            Fault::Error(0) => (Fault::None, true),
            Fault::Error(n) => (Fault::Error(n - 1), false),
            Fault::End(0) => (Fault::End(0), true),
            Fault::End(n) => (Fault::End(n - 1), false),
        };
        FAULT.set(next);
        if fails {
            Err(io::Error::other("fault"))
        } else {
            Ok(())
        }
    }
}
