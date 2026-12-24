//! Which lines of an event stay when its script was edited.

use sb_scripts::emevd::Instruction;

use crate::emevd_core::LineSource;

/// Where a line of the new script comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Matched {
    /// The line at this place, as it was.
    Same(usize),
    /// The line at this place with other arguments.
    Patched(usize),
    New,
}

impl Matched {
    pub fn is_patched(self) -> bool {
        matches!(self, Self::Patched(_))
    }

    pub fn source(self, old: &[u32], new: &Instruction) -> LineSource {
        match self {
            Self::Same(line) | Self::Patched(line) => LineSource::Old(old[line]),
            Self::New => LineSource::New(new.clone()),
        }
    }
}

/// Above this many pairs of lines only the ends of an event are compared.
const MOST_PAIRS: usize = 4_000_000;

/// The longest rows of equal lines stay. Between them a line stays when it only got other arguments.
pub(super) fn matched(old: &[Instruction], new: &[Instruction]) -> Vec<Matched> {
    let start = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let end = old_rest.iter().rev().zip(new_rest.iter().rev()).take_while(|(old, new)| old == new).count();
    let (olds, news) = (&old_rest[..old_rest.len() - end], &new_rest[..new_rest.len() - end]);

    let mut all: Vec<_> = (0..start).map(Matched::Same).collect();
    let (mut from, mut to) = (0, 0);
    for (a, b) in common(olds, news).into_iter().chain([(olds.len(), news.len())]) {
        let mut next = from;
        for line in &news[to..b] {
            let is_like = |old: &Instruction| {
                (old.bank, old.id, old.layer, old.arg_data.len())
                    == (line.bank, line.id, line.layer, line.arg_data.len())
            };
            all.push(match olds[next..a].iter().position(is_like) {
                Some(place) => {
                    next += place + 1;
                    Matched::Patched(start + next - 1)
                }
                None => Matched::New,
            });
        }
        if a < olds.len() {
            all.push(Matched::Same(start + a));
        }
        (from, to) = (a + 1, b + 1);
    }
    all.extend((old.len() - end..old.len()).map(Matched::Same));
    all
}

/// The pairs of a longest common subsequence.
fn common(old: &[Instruction], new: &[Instruction]) -> Vec<(usize, usize)> {
    let width = new.len() + 1;
    if old.is_empty() || new.is_empty() || old.len() * new.len() > MOST_PAIRS {
        return Vec::new();
    }
    // The length of the longest one from each pair on
    let mut lengths = vec![0u32; (old.len() + 1) * width];
    for a in (0..old.len()).rev() {
        for b in (0..new.len()).rev() {
            lengths[a * width + b] = match old[a] == new[b] {
                true => lengths[(a + 1) * width + b + 1] + 1,
                false => lengths[(a + 1) * width + b].max(lengths[a * width + b + 1]),
            };
        }
    }
    let (mut a, mut b, mut pairs) = (0, 0, Vec::new());
    while a < old.len() && b < new.len() {
        if old[a] == new[b] {
            pairs.push((a, b));
            (a, b) = (a + 1, b + 1);
        } else if lengths[(a + 1) * width + b] >= lengths[a * width + b + 1] {
            a += 1;
        } else {
            b += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<Instruction> {
        let line = |part: &str| {
            let (id, arg) = part.split_at(1);
            Instruction::new(0, id.as_bytes()[0].into(), arg.bytes().collect())
        };
        text.split(' ').filter(|part| !part.is_empty()).map(line).collect()
    }

    fn check(old: &str, new: &str, expected: &str) {
        let text = |of: Matched| match of {
            Matched::Same(line) => line.to_string(),
            Matched::Patched(line) => format!("~{line}"),
            Matched::New => "+".to_owned(),
        };
        let found: Vec<_> = matched(&lines(old), &lines(new)).into_iter().map(text).collect();
        assert_eq!(found.join(" "), expected, "{old} -> {new}");
    }

    #[test]
    fn lines_that_stay_are_found() {
        check("", "a b", "+ +");
        check("a b", "", "");
        check("a1 b1 c1", "a1 b2 c1", "0 ~1 2");
        check("a1 b1 c1 d1", "a1 c1 b1 d1", "0 2 + 3");
        check("a1 b1 c1", "a1 x1 b1 b3 c1", "0 + 1 + 2");
        check("a1 a2 a3", "a4 a2 a5", "~0 1 ~2");
        check("a1 b1", "b2 a2", "~1 +");
        check("a1", "a12", "+");
        check("a1 a1", "a1", "0");
    }
}
