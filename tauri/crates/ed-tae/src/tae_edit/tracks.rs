use std::collections::BTreeSet;

/// Which types of events the graph of a view shows, and how, in every animation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracks {
    hidden: BTreeSet<i32>,
    /// Only this type is shown, whatever is hidden.
    only: Option<i32>,
    /// All events of these types are in one row, over each other.
    collapsed: BTreeSet<i32>,
}

impl Tracks {
    pub fn is_shown(&self, event_type: i32) -> bool {
        self.only.map_or(!self.hidden.contains(&event_type), |only| only == event_type)
    }

    pub fn is_collapsed(&self, event_type: i32) -> bool {
        self.collapsed.contains(&event_type)
    }

    /// Whether some types may not be shown.
    pub fn is_filtering(&self) -> bool {
        self.only.is_some() || !self.hidden.is_empty()
    }

    pub fn only(&self) -> Option<i32> {
        self.only
    }

    pub fn hidden_count(&self) -> usize {
        self.hidden.len()
    }

    pub fn hide(&mut self, event_type: i32) {
        self.only.take_if(|only| *only == event_type);
        self.hidden.insert(event_type);
    }

    pub fn show_only(&mut self, event_type: Option<i32>) {
        self.only = event_type;
    }

    pub fn show_all(&mut self) {
        self.only = None;
        self.hidden.clear();
    }

    pub fn collapse(&mut self, event_type: i32, is_collapsed: bool) {
        if is_collapsed {
            self.collapsed.insert(event_type);
        } else {
            self.collapsed.remove(&event_type);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_hidden_and_shown_alone() {
        let mut tracks = Tracks::default();
        tracks.hide(1);
        tracks.show_only(Some(2));
        assert_eq!([1, 2, 3].map(|kind| tracks.is_shown(kind)), [false, true, false]);
        tracks.hide(2);
        assert_eq!([1, 2, 3].map(|kind| tracks.is_shown(kind)), [false, false, true]);
        assert_eq!((tracks.only(), tracks.hidden_count()), (None, 2));
        tracks.show_all();
        assert!(!tracks.is_filtering() && tracks.is_shown(1));
    }
}
