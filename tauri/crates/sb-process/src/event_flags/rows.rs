//! The flags that the tool lists (`EventFlagTool.cs`, "Rows").

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use sb_contract::list::ListContent;
use sb_contract::{DocId, ListRow, ListSource, Project, Result};
use sb_project::project_model::{AliasType, Aliases, ProjectModel};
use sb_settings::settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::monitor::{ChangeKind, FlagChange};
use super::EventFlags;

/// The most flags that are listed.
const LIMIT: usize = 200_000;

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EventFlagsArgs")]
pub(super) struct FlagsArgs {
    view: FlagView,
    /// `1000-1999`, a number, or part of a name or a range's description.
    filter: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "EventFlagView")]
enum FlagView {
    /// Every flag that has changed, the newest first.
    Changed,
    /// Every change. The ids of these rows are the numbers of the changes, and in all others the flags.
    Log,
    On,
    Named,
    Range,
}

/// What a filter means.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FlagFilter {
    Nothing,
    Range(RangeInclusive<i64>),
    /// IDs that have these digits. In the view of a range it is the block of 1000 flags with this one.
    Digits(String, RangeInclusive<i64>),
    /// In lower case.
    Text(String),
}

impl FlagFilter {
    fn parse(filter: &str) -> Self {
        let filter = filter.trim();
        if filter.is_empty() {
            return Self::Nothing;
        }
        // Not the sign of the first number
        let dash = filter.char_indices().skip(1).find(|(_, letter)| *letter == '-').map(|(at, _)| at);
        let number = |text: &str| text.trim().parse::<i64>().ok();
        let ends = dash.and_then(|at| Some((number(&filter[..at])?, number(&filter[at + 1..])?)));
        if let Some((a, b)) = ends {
            return Self::Range(a.min(b)..=a.max(b));
        }
        let digits = filter.bytes().all(|digit| digit.is_ascii_digit()).then(|| filter.parse::<i64>().ok()).flatten();
        match digits {
            Some(flag) => {
                let first = flag / 1000 * 1000;
                Self::Digits(filter.to_owned(), first..=first.saturating_add(999))
            }
            None => Self::Text(filter.to_lowercase()),
        }
    }

    fn range(&self) -> Option<&RangeInclusive<i64>> {
        match self {
            Self::Range(range) | Self::Digits(_, range) => Some(range),
            _ => None,
        }
    }
}

struct Flags<'a> {
    flags: &'a EventFlags,
    aliases: &'a Aliases,
    words: std::sync::Arc<Localization>,
}

impl<'a> Flags<'a> {
    fn of(project: &'a Project) -> Result<Self> {
        let flags = project.parts.get::<EventFlags>()?;
        Ok(Self { flags, aliases: &project.parts.get::<ProjectModel>()?.aliases, words: flags.words() })
    }

    fn name(&self, flag: i64) -> &'a str {
        self.aliases.name(AliasType::EventFlags, &flag.to_string()).unwrap_or_default()
    }

    fn summary(&self, flag: i64) -> String {
        self.flags.describe(flag).and_then(|info| info.summary(&self.words)).unwrap_or_default()
    }

    fn matches(&self, flag: i64, filter: &FlagFilter) -> bool {
        match filter {
            FlagFilter::Nothing => true,
            FlagFilter::Range(range) => range.contains(&flag),
            FlagFilter::Digits(digits, _) => flag.to_string().contains(digits),
            FlagFilter::Text(text) => {
                self.name(flag).to_lowercase().contains(text) || self.summary(flag).to_lowercase().contains(text)
            }
        }
    }

    /// The ids of the rows in order, and one more than [`LIMIT`] when there are more.
    fn ids(&self, view: FlagView, filter: &FlagFilter) -> Vec<u32> {
        let monitor = self.flags.monitor();
        let all = 0..=i64::from(u32::MAX);
        let flags: Vec<i64> = match view {
            FlagView::Log => {
                let shown = |change: &FlagChange| match change.kind {
                    ChangeKind::Flag => self.matches(change.flag, filter),
                    _ => *filter == FlagFilter::Nothing,
                };
                return monitor.log().iter().filter(|change| shown(change)).map(|change| change.number).collect();
            }
            FlagView::Changed => monitor.latest().iter().map(|change| change.flag).collect(),
            FlagView::On => match filter {
                FlagFilter::Range(range) => monitor.on(range),
                _ => monitor.on(&all),
            },
            FlagView::Named => {
                let names = self.aliases.list(AliasType::EventFlags).iter().filter(|alias| !alias.name.is_empty());
                let flags: BTreeSet<i64> = names.filter_map(|alias| alias.id.trim().parse().ok()).collect();
                flags.into_iter().collect()
            }
            FlagView::Range => {
                let Some(range) = filter.range() else { return Vec::new() };
                let range = (*range.start()).max(1)..=(*range.end()).min(u32::MAX.into());
                return to_ids(monitor.stored(&range, LIMIT + 1).unwrap_or_else(|| self.stored_by_lists(&range)));
            }
        };
        to_ids(flags.into_iter().filter(|flag| self.matches(*flag, filter)).take(LIMIT + 1))
    }

    /// Before the game was read: those that the lists of Elden Ring have, or else every number.
    fn stored_by_lists(&self, range: &RangeInclusive<i64>) -> Vec<i64> {
        let blocks = range.start() / 1000..=range.end() / 1000;
        let stored = blocks.filter(|block| {
            let is_stored = |allocation: &std::sync::Arc<super::EventFlagAllocation>| {
                // Flag 0 is none, but its block is stored
                allocation.is_stored(block * 1000 + 1)
            };
            self.flags.allocation().is_none_or(is_stored)
        });
        let flags = stored.flat_map(|block| block * 1000..=block * 1000 + 999);
        flags.filter(|flag| range.contains(flag)).take(LIMIT + 1).collect()
    }

    /// Unix time of the change in milliseconds, the flag, `on`, `off` or nothing, its name, its range, more about that, how
    /// often it has changed, and `written` if the program did it. For what isn't a flag, `Baseline` or `Load` instead of the
    /// flag.
    fn row(&self, view: FlagView, id: u32) -> ListRow {
        let monitor = self.flags.monitor();
        let (flag, change, on) = if view == FlagView::Log {
            let Some(change) = monitor.change_numbered(id) else { return ListRow::gone(id) };
            if change.kind != ChangeKind::Flag {
                return ListRow::new(id, vec![change.at.to_string(), format!("{:?}", change.kind)]);
            }
            (change.flag, Some(change), Some(change.on))
        } else {
            let flag = i64::from(id);
            (flag, monitor.last_change(flag), monitor.is_on(flag))
        };
        let info = self.flags.describe(flag);
        let state = on.map_or("", |on| if on { "on" } else { "off" });
        ListRow::new(
            id,
            vec![
                change.map(|change| change.at.to_string()).unwrap_or_default(),
                flag.to_string(),
                state.to_owned(),
                self.name(flag).to_owned(),
                info.as_ref().and_then(|info| info.summary(&self.words)).unwrap_or_default(),
                info.map(|info| info.tooltip(&self.words)).unwrap_or_default(),
                change.map(|change| change.count.to_string()).unwrap_or_default(),
                change.filter(|change| change.written).map(|_| "written".to_owned()).unwrap_or_default(),
            ],
        )
    }

    fn docs(&self) -> Vec<DocId> {
        vec![self.flags.doc()]
    }
}

fn to_ids(flags: impl IntoIterator<Item = i64>) -> Vec<u32> {
    flags.into_iter().filter_map(|flag| flag.try_into().ok()).collect()
}

/// What the list `event-flags/flags` shows. The page asks for a new one when the version of the state is another.
pub(super) struct FlagList;

impl ListSource for FlagList {
    fn build(&self, project: &Project, args: &serde_json::Value) -> Result<ListContent> {
        let args = FlagsArgs::deserialize(args)?;
        let flags = Flags::of(project)?;
        let mut rows = flags.ids(args.view, &FlagFilter::parse(&args.filter));
        rows.truncate(LIMIT);
        Ok(ListContent { rows, docs: flags.docs() })
    }

    fn rows(&self, project: &Project, args: &serde_json::Value, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = FlagsArgs::deserialize(args)?;
        let flags = Flags::of(project)?;
        Ok(ids.iter().map(|id| flags.row(args.view, *id)).collect())
    }

    fn text(&self, project: &Project, args: &serde_json::Value, id: u32) -> Result<String> {
        let mut row = Flags::of(project)?.row(FlagsArgs::deserialize(args)?.view, id);
        Ok(if row.cells.len() > 1 { row.cells.swap_remove(1) } else { String::new() })
    }
}

/// What to say above the list.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct FoundFlags {
    count: u32,
    /// There are more than are listed.
    truncated: bool,
    /// The view of a range needs one in the filter.
    needs_range: bool,
    version: u32,
    docs: Vec<DocId>,
}

pub(super) fn found(project: &Project, args: FlagsArgs) -> Result<FoundFlags> {
    let flags = Flags::of(project)?;
    let filter = FlagFilter::parse(&args.filter);
    let count = flags.ids(args.view, &filter).len();
    Ok(FoundFlags {
        count: count.min(LIMIT) as u32,
        truncated: count > LIMIT,
        needs_range: args.view == FlagView::Range && filter.range().is_none(),
        version: project.version(),
        docs: flags.docs(),
    })
}
