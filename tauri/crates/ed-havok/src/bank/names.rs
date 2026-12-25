//! The names and IDs of the files in a binder (`HavokBinderUtils.cs`). Their folders are separated by backslashes in nearly
//! all binders.

use std::collections::HashSet;

use sb_io::encoding::to_lower_invariant;

/// `c0000.hkx` of `N:\GR\data\...\c0000.hkx`.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// The folder with its last separator, and the name.
fn split_folder(path: &str) -> (&str, &str) {
    path.split_at(path.len() - file_name(path).len())
}

/// `Path.GetFileNameWithoutExtension`: `c0000.hkx` of `...\c0000.hkx.dcx`.
pub(crate) fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub fn is_dcx_name(path: &str) -> bool {
    has_extension(path, ".dcx")
}

pub(crate) fn has_extension(path: &str, extension: &str) -> bool {
    let end = path.len().checked_sub(extension.len()).and_then(|start| path.get(start..));
    end.is_some_and(|end| end.eq_ignore_ascii_case(extension))
}

/// The name without `.hkx` and `.dcx`, and those.
fn split_extensions(name: &str) -> (&str, &str) {
    let mut stem = name;
    while has_extension(stem, ".hkx") || has_extension(stem, ".dcx") {
        stem = &stem[..stem.len() - 4];
    }
    name.split_at(stem.len())
}

/// The path with another name. Folder and extensions stay.
pub(super) fn renamed(path: &str, name: &str) -> String {
    let (folder, old) = split_folder(path);
    format!("{folder}{name}{}", split_extensions(old).1)
}

/// The path with another name, which has its extension.
pub(super) fn beside(path: &str, name: &str) -> String {
    format!("{}{name}", split_folder(path).0)
}

/// Whether Windows takes it as the name of a file.
pub(super) fn is_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(|c: char| c < ' ' || "\"<>|:*?\\/".contains(c))
}

/// The names of a binder, to find free ones. Case doesn't count.
pub(super) struct Names(HashSet<String>);

impl Names {
    pub fn new<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Self(names.into_iter().map(to_lower_invariant).collect())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains(&to_lower_invariant(name))
    }

    /// Takes the name, or that with the first free number: `c0000_1.hkx`. C# calls every copy `.hkx`, also that of an event
    /// file, and loses the folder of a name with `/`.
    pub fn take(&mut self, name: &str) -> String {
        let (folder, file) = split_folder(name);
        let (rest, dcx) = file.split_at(file.len() - if is_dcx_name(file) { 4 } else { 0 });
        let (stem, extension) = rest.split_at(rest.rfind('.').unwrap_or(rest.len()));
        let numbered = (1..).map(|number| format!("{folder}{stem}_{number}{extension}{dcx}"));
        let free = [name.to_owned()].into_iter().chain(numbered).find(|name| !self.has(name)).unwrap_or_default();
        self.0.insert(to_lower_invariant(&free));
        free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_names() {
        let path = r"N:\GR\data\Behaviors\c0000.hkx.dcx";
        assert_eq!((file_name(path), stem(path), stem("a/b")), ("c0000.hkx.dcx", "c0000.hkx", "b"));
        assert_eq!(renamed(path, "c1000"), r"N:\GR\data\Behaviors\c1000.hkx.dcx");
        assert_eq!(renamed("a/c0000.HKX", "b.c"), "a/b.c.HKX");
        assert_eq!(renamed(r"N:\a.tae", "b.tae"), r"N:\b.tae");
        assert_eq!(beside(path, "x.hkx"), r"N:\GR\data\Behaviors\x.hkx");
        assert_eq!(beside("a.hkx", "x.hkx"), "x.hkx");
        assert!(["c0000", "a b.hkx", "é"].into_iter().all(is_file_name));
        assert!(!["", "a/b", r"a\b", "a:b", "a?", "a\n"].into_iter().any(is_file_name));
    }

    #[test]
    fn free_names() {
        let mut names = Names::new([r"N:\a\c0000.hkx", r"N:\a\c0000_1.HKX", "b.hkx.dcx", "e/a.tae", "plain"]);
        let taken = [r"N:\a\C0000.hkx", r"N:\a\c0000.hkx", "b.hkx.dcx", "e/a.tae", "plain", "new.hkx"];
        assert_eq!(
            taken.map(|name| names.take(name)),
            [r"N:\a\C0000_2.hkx", r"N:\a\c0000_3.hkx", "b_1.hkx.dcx", "e/a_1.tae", "plain_1", "new.hkx"]
        );
        assert!(names.has("NEW.hkx"));
    }
}
