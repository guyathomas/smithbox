//! Names of files, and the order lists are shown in.

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};

fn collator() -> &'static CollatorBorrowed<'static> {
    static COLLATOR: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR.get_or_init(|| {
        Collator::try_new(Default::default(), CollatorOptions::default()).expect("the root collation is compiled in")
    })
}

/// The order in which .NET sorts texts: by letters first, so `a_2` is before `A_10b` and both before `b`. File lists use it.
pub fn culture_order(a: &str, b: &str) -> Ordering {
    collator().compare(a, b)
}

/// Compares like [`culture_order`], for sorting long lists by a cached key.
pub fn culture_key(text: &str) -> Vec<u8> {
    let mut key = Vec::with_capacity(text.len() * 2 + 4);
    let Ok(()) = collator().write_sort_key_to(text, &mut key);
    key
}

/// Numbers inside the text count by their value, and case doesn't: `AliasEntry.CompareTo`, the order of aliases in a file.
pub fn natural_order(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(first), Some(second)) = (a.chars().next(), b.chars().next()) else {
            return a.encode_utf16().count().cmp(&b.encode_utf16().count());
        };
        if first.is_ascii_digit() && second.is_ascii_digit() {
            let (number, rest) = split_number(a);
            let (other, other_rest) = split_number(b);
            let order = number.len().cmp(&other.len()).then_with(|| number.cmp(other));
            if order.is_ne() {
                return order;
            }
            (a, b) = (rest, other_rest);
        } else {
            let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
            let order = lower(first).cmp(&lower(second));
            if order.is_ne() {
                return order;
            }
            (a, b) = (&a[first.len_utf8()..], &b[second.len_utf8()..]);
        }
    }
}

/// The digits at the start without leading zeros, and the rest.
fn split_number(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    (text[..end].trim_start_matches('0'), &text[end..])
}

/// Not allowed in the name of a file on Windows. The same everywhere, as a project may be moved.
fn is_forbidden(c: char) -> bool {
    c < ' ' || matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/')
}

/// For files of the game: allowed on Windows and plain ASCII.
pub fn is_valid_file_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii() && !is_forbidden(c))
}

/// Whether a name the user typed can be a file in a folder. It can't lead to another folder or mean a device of Windows.
pub fn is_safe_file_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let is_device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"]
            .iter()
            .any(|device| stem.strip_prefix(device).is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9'])));
    !name.trim().is_empty() && !name.contains(is_forbidden) && !name.ends_with([' ', '.']) && !is_device
}

/// The name with `_` for everything a file name can't have.
pub fn to_file_name(name: &str) -> String {
    name.replace(is_forbidden, "_")
}

/// The name without its folder and extension, and without `.dcx`.
pub fn pure_file_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = split_extension(name).0;
    if path.contains(".dcx") {
        split_extension(stem).0
    } else {
        stem
    }
}

/// `a.b.c` is `a.b` and `c`. The extension is empty without one.
pub(super) fn split_extension(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or((name, ""))
}
