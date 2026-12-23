//! Resources are found by name: the name of their file in lower case, without extensions. `N:\GR\chr\C1234.flver.dcx` and
//! `c1234.flver` are both `c1234`. `ResourceName.cs`, with `LocatorUtils.IsTPF`.

use sb_io::encoding::to_lower_invariant;

/// The extensions that aren't part of a name. What follows any other dot belongs to it.
const EXTENSIONS: [&str; 13] =
    [".dcx", ".flver", ".flv", ".hkx", ".nvm", ".tpf", ".dds", ".tga", ".tif", ".tiff", ".png", ".bmp", ".jpg"];

/// The name of a resource, from its path or from any spelling of the name.
pub fn normalize(path: &str) -> String {
    let mut name = file_name(path);
    let shorter = |name| EXTENSIONS.iter().find_map(|end| without_end(name, end)).filter(|name| !name.is_empty());
    while let Some(stem) = shorter(name) {
        name = stem;
    }
    to_lower_invariant(name)
}

/// What follows the last slash of either kind. Paths in the games' files have `\`.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Where the data of a split binder is when its header is in another binder: `chr/c1202.chrtpfbdt` for the
/// `c1202.chrtpfbhd` in `chr/c1202.chrbnd.dcx`. The slashes stay as they are, so that it works for paths on disk too.
pub fn nested_split_data_path(binder: &str, header: &str) -> String {
    let header = file_name(header);
    let header = without_end(header, ".dcx").unwrap_or(header);
    let folder = &binder[..binder.len() - file_name(binder).len()];
    // Only ASCII changes its case here, so the place is the same in both
    match header.to_ascii_lowercase().rfind("bhd") {
        Some(at) => format!("{folder}{}bdt{}", &header[..at], &header[at + 3..]),
        None => format!("{folder}{header}"),
    }
}

/// Whether a file is a TPF, by its name.
pub fn is_tpf(path: &str) -> bool {
    [".tpf", ".tpf.dcx"].iter().any(|end| without_end(path, end).is_some())
}

/// The text before `end`, in any case.
fn without_end<'a>(text: &'a str, end: &str) -> Option<&'a str> {
    let (start, found) = text.split_at_checked(text.len().checked_sub(end.len())?)?;
    found.eq_ignore_ascii_case(end).then_some(start)
}
