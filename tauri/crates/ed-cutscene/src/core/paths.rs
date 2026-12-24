//! The names of cutscenes, cuts and Havok files, and the paths with them.

/// `cut0010/a0000`, from the path of an entry (`...\s10_00_0020\cut0010\a0000.hkx`) or of an animation resource
/// (`...\s10_00_0020\cut0010\hkx\a0000.HKT`): the nearest folder that begins with `cut`, and the name without its extension.
pub fn havok_key(path: &str) -> Option<String> {
    let mut parts = path.split(['\\', '/']).filter(|part| !part.is_empty()).rev();
    let name = parts.next()?;
    let stem = name.rfind('.').map_or(name, |dot| &name[..dot]);
    let cut = parts.find(|part| part.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("cut")))?;
    Some(sb_io::encoding::to_lower_invariant(&format!("{cut}/{stem}")))
}

/// The folder of an animation resource's path: `cut0010`.
pub fn cut_folder(path: &str) -> Option<String> {
    let mut key = havok_key(path)?;
    key.truncate(key.find('/')?);
    Some(key)
}

/// Replaces the folders of one name in a path.
pub fn replace_folder(path: &str, old: &str, new: &str) -> String {
    let mut path = path.to_owned();
    for separator in ['\\', '/'] {
        path = replace_ignore_case(
            &path,
            &format!("{separator}{old}{separator}"),
            &format!("{separator}{new}{separator}"),
        );
    }
    path
}

pub(crate) fn replace_ignore_case(text: &str, old: &str, new: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while !old.is_empty() {
        let found = rest
            .char_indices()
            .map(|(at, _)| at)
            .find(|&at| rest.get(at..at + old.len()).is_some_and(|part| part.eq_ignore_ascii_case(old)));
        let Some(at) = found else { break };
        result.push_str(&rest[..at]);
        result.push_str(new);
        rest = &rest[at + old.len()..];
    }
    result + rest
}

/// Whether a name is one that a script can play: `s10_00_0020`.
pub fn is_cutscene_name(name: &str) -> bool {
    has_shape(name, "s00_00_0000")
}

/// The number of a cut's name: 10 for `cut0010`.
pub fn cut_number(name: &str) -> Option<i32> {
    has_shape(name, "cut0000").then(|| name[3..].parse().ok()).flatten()
}

/// Whether a text is like a sample, in which 0 is any digit and letters can be in any case.
pub(crate) fn has_shape(text: &str, sample: &str) -> bool {
    let is_like = |(byte, sample): (u8, u8)| match sample {
        b'0' => byte.is_ascii_digit(),
        _ => byte.eq_ignore_ascii_case(&sample),
    };
    text.len() == sample.len() && text.bytes().zip(sample.bytes()).all(is_like)
}
