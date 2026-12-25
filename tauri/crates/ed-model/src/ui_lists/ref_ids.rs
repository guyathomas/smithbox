/// Reference ids of dummies, written as numbers and ranges: `220`, `200-299`, `100, 120, 300-310` (`RefIdQuery`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefIds(Vec<(i32, i32)>);

impl RefIds {
    /// `None` when the text is no list of numbers and ranges.
    pub fn parse(text: &str) -> Option<Self> {
        let number = |text: &str| text.trim().parse::<i32>().ok();
        let range = |part: &str| {
            // A dash after the first character separates, so that `-1` stays a number
            let dash = part.char_indices().skip(1).find(|(_, letter)| *letter == '-');
            match dash {
                Some((at, _)) => {
                    let (from, to) = (number(&part[..at])?, number(&part[at + 1..])?);
                    Some((from.min(to), from.max(to)))
                }
                None => number(part).map(|id| (id, id)),
            }
        };
        let parts = text.split(',').map(str::trim).filter(|part| !part.is_empty());
        let ranges = parts.map(range).collect::<Option<Vec<_>>>()?;
        (!ranges.is_empty()).then_some(Self(ranges))
    }

    pub fn contains(&self, id: i32) -> bool {
        self.0.iter().any(|(from, to)| (*from..=*to).contains(&id))
    }
}

#[cfg(test)]
mod tests {
    use super::RefIds;

    #[test]
    fn numbers_and_ranges() {
        let ids = RefIds::parse(" 100, 310-300,, -1 ,-5--3").unwrap();
        for id in [100, 300, 305, 310, -1, -5, -4, -3] {
            assert!(ids.contains(id), "{id}");
        }
        for id in [99, 101, 299, 311, 0, 1, -2, -6] {
            assert!(!ids.contains(id), "{id}");
        }
        for text in ["", " , ", "a", "1-", "1-2-3", "5, x", "99999999999"] {
            assert_eq!(RefIds::parse(text), None, "{text}");
        }
    }
}
