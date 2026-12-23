use crate::tae_data::TimeActBanks;

/// What objects have in common: the ids of their source, time act and animation. `None` for what they don't.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Common {
    pub source: Option<u32>,
    pub entry: Option<u32>,
    pub animation: Option<u32>,
}

impl Common {
    /// Of sources, time acts, animations and events. `None` when none of them is there.
    pub fn of(banks: &TimeActBanks, objects: impl IntoIterator<Item = u32>) -> Option<Self> {
        let place = |uid| match banks.find(uid) {
            Some(place) => {
                let animation = place.animation.map(|animation| animation.uid);
                Some(Self { source: Some(place.source.uid), entry: Some(place.entry.uid), animation })
            }
            None => {
                banks.source(uid).ok().map(|source| Self { source: Some(source.uid), entry: None, animation: None })
            }
        };
        objects.into_iter().filter_map(place).reduce(|a, b| {
            let source = a.source.filter(|_| a.source == b.source);
            let entry = a.entry.filter(|_| a.entry == b.entry && source.is_some());
            Self { source, entry, animation: a.animation.filter(|_| a.animation == b.animation && entry.is_some()) }
        })
    }

    /// `c0000 / a000 / a000_003000`. `None` when they are of several sources (`TimeActHistoryTool.DescribeWhere`).
    pub fn text(self, banks: &TimeActBanks) -> Option<String> {
        let source = banks.source(self.source?).ok()?;
        let mut parts = vec![source.name.clone()];
        if let Some(entry) = self.entry.and_then(|entry| source.entry(entry)) {
            parts.push(entry.file.name.clone());
            let animation = self.animation.and_then(|animation| entry.time_act.as_ref()?.animation(animation));
            parts.extend(animation.map(|animation| source.animation_name(entry, animation)));
        }
        Some(parts.join(" / "))
    }
}
