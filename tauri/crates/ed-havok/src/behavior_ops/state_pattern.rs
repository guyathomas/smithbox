use fancy_regex::{Error, ParseError, Regex};

/// The regular expression for the names of the states that a template can copy, which is written for .NET.
///
/// `ed_param` has all of that syntax for its searches. Here only the classes are rewritten, since `fancy_regex` takes some of them
/// without an error and with another meaning. It also does so with `\<`, `\>` and `{,3}`, which .NET takes as they are.
pub(super) struct StatePattern {
    regex: Regex,
    /// The first group of .NET, which counts those with a name after the others.
    group: usize,
}

impl StatePattern {
    pub fn new(pattern: &str) -> Result<Self, Error> {
        let regex = Regex::new(&translate(pattern)?)?;
        let group = regex.capture_names().skip(1).position(|name| name.is_none()).unwrap_or(0) + 1;
        Ok(Self { regex, group })
    }

    /// What the first group has of a name: the animation id.
    pub fn id<'n>(&self, name: &'n str) -> Option<&'n str> {
        Some(self.regex.captures(name).ok()??.get(self.group)?.as_str())
    }
}

fn translate(pattern: &str) -> Result<String, Error> {
    let mut rest = pattern;
    let mut text = String::new();
    while let Some(at) = rest.find(['\\', '[']) {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('[') {
            rest = &rest[1..];
            let class = class(&mut rest);
            text += &class.ok_or_else(|| Error::ParseError(pattern.len() - rest.len(), ParseError::InvalidClass))?;
        } else {
            let end = rest.char_indices().nth(2).map_or(rest.len(), |(end, _)| end);
            text.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    Ok(text + rest)
}

/// A class from behind its bracket. `None` when it is wrong.
///
/// In .NET only `-[...]` at the end of one is an operator, and takes away what the class in it has: `[a-z-[aeiou]]`. In Rust that is
/// `[[a-z]--[aeiou]]`, and `[`, `&&`, `--` and `~~` are operators anywhere.
fn class(rest: &mut &str) -> Option<String> {
    let mut text = String::new();
    let mut depth = 0;
    while push_class(&mut text, rest)? {
        depth += 1;
    }
    for _ in 0..depth {
        *rest = rest.strip_prefix(']')?;
    }
    Some(text + &"]".repeat(depth))
}

/// Writes a class up to its end, or to the one that is taken away from it. The answer is whether there is one.
fn push_class(text: &mut String, rest: &mut &str) -> Option<bool> {
    let mut items = String::from("[");
    if let Some(behind) = rest.strip_prefix('^') {
        *rest = behind;
        items.push('^');
    }
    let start = rest.len();
    loop {
        if rest.len() < start {
            if let Some(behind) = rest.strip_prefix(']') {
                *rest = behind;
                *text += &(items + "]");
                return Some(false);
            }
            if let Some(behind) = rest.strip_prefix("-[") {
                *rest = behind;
                *text += &format!("[{items}]--");
                return Some(true);
            }
        }
        let is_character = push_character(&mut items, rest)?;
        if is_character && rest.starts_with('-') && !rest.starts_with("-]") && !rest.starts_with("-[") {
            *rest = &rest[1..];
            items.push('-');
            push_character(&mut items, rest)?;
        }
    }
}

/// Writes the next character of a class. The answer is whether it can begin a range, which `\d` and `\p{L}` can't.
fn push_character(text: &mut String, rest: &mut &str) -> Option<bool> {
    let mut characters = rest.chars();
    let mut can_begin = true;
    match characters.next()? {
        '\\' => {
            let kind = characters.next()?;
            can_begin = !matches!(kind, 'd' | 'D' | 's' | 'S' | 'w' | 'W' | 'p' | 'P');
            if matches!(kind, 'p' | 'P') {
                characters.by_ref().find(|c| *c == '}')?;
            }
            text.push_str(&rest[..rest.len() - characters.as_str().len()]);
        }
        c => {
            if matches!(c, '[' | ']' | '-' | '&' | '~') {
                text.push('\\');
            }
            text.push(c);
        }
    }
    *rest = characters.as_str();
    Some(can_begin)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those of .NET for some names, in the fixture of HavokBehaviorOpsTemplates.
    #[test]
    fn finds_the_ids_that_dotnet_finds() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Fixture {
            patterns: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Case {
            pattern: String,
            names: Vec<String>,
            /// `None` when .NET refuses the pattern.
            ids: Option<Vec<Option<String>>>,
        }
        let fixture = include_str!("../../tests/fixtures/behavior_ops_templates/templates.json");
        let Fixture { patterns } = serde_json::from_str(fixture).unwrap();
        for Case { pattern, names, ids } in patterns {
            let ours = StatePattern::new(&pattern).ok();
            let ours = ours.map(|ours| names.iter().map(|name| ours.id(name).map(str::to_owned)).collect::<Vec<_>>());
            assert_eq!(ours, ids, "{pattern} {names:?}");
        }
    }
}
