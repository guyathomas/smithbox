//! What the merges of all editors share: where the other side comes from, and the plan that the user goes through before it is
//! applied. Package `script-text-merge` (tauri/docs/packages/script-text-merge.md), which has the first of them.
//!
//! An editor fills a [`Plan`] and answers `<editor>/merge/…` with it. The panel for that is `$lib/merge`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sb_contract::{AppError, Descriptor, Part, Project, ProjectType, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{OpenOptions, ProjectFiles, Text};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use crate::app_host::{prepare_oodle, text, Projects};

/// Where the other side is read from.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum MergeFrom {
    /// Another project of the list, which needn't be open.
    Project { guid: String },
    /// The folder of a mod, or one inside of it.
    Folder { path: String },
    /// One file, such as an export.
    File { path: String },
}

/// What a conflict is at first. The settings `…_Merge_Conflict_Mode` have it as a number, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum MergeConflicts {
    KeepMine,
    TakeTheirs,
    AskEach,
}

impl MergeConflicts {
    pub fn choice(self) -> MergeChoice {
        match self {
            Self::KeepMine => MergeChoice::Mine,
            Self::TakeTheirs => MergeChoice::Theirs,
            Self::AskEach => MergeChoice::Unresolved,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum MergeKind {
    /// Only they have it.
    Added,
    /// Only they changed it.
    Changed,
    /// Both changed it, each in another way.
    Conflict,
    /// They deleted something of the game that is still here.
    Removed,
}

/// What comes of an item. All but conflicts have a tick, which stands for `Theirs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MergeChoice {
    Unresolved,
    Mine,
    Theirs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum MergeFilter {
    All,
    Added,
    Changed,
    Conflicts,
    Unresolved,
    Removed,
}

/// One difference, with what the editor knows of it.
#[derive(Debug, Clone)]
pub struct Item<I> {
    /// One of the project's ids.
    pub id: u32,
    pub kind: MergeKind,
    pub choice: MergeChoice,
    pub of: I,
}

impl<I> Item<I> {
    fn passes(&self, filter: MergeFilter) -> bool {
        match filter {
            MergeFilter::All => true,
            MergeFilter::Added => self.kind == MergeKind::Added,
            MergeFilter::Changed => self.kind == MergeKind::Changed,
            MergeFilter::Conflicts => self.kind == MergeKind::Conflict,
            MergeFilter::Unresolved => self.choice == MergeChoice::Unresolved,
            MergeFilter::Removed => self.kind == MergeKind::Removed,
        }
    }

    /// The cells of a row begin with these. The next one is its name, which can be clicked, and the panel of the editor knows
    /// the others.
    pub fn cells(&self, rest: impl IntoIterator<Item = String>) -> Vec<String> {
        [format!("{:?}", self.kind), format!("{:?}", self.choice)].into_iter().chain(rest).collect()
    }
}

/// The differences in one file.
#[derive(Debug, Clone)]
pub struct Group<G, I> {
    pub id: u32,
    /// An unticked file is left as it is, whatever its items say.
    pub is_included: bool,
    pub of: G,
    pub items: Vec<Item<I>>,
}

/// What a merge would do, until it is applied or another one takes its place.
#[derive(Debug, Clone)]
pub struct Plan<G, I> {
    /// Each analysis has another. Choices for an older one are refused.
    pub run: u32,
    /// The name of the other side.
    pub source: String,
    pub groups: Vec<Group<G, I>>,
}

/// The plans of an editor by the number of the view.
pub struct Plans<P>(HashMap<u32, P>);

impl<P> Default for Plans<P> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<P: Send + Sync + 'static> Part for Plans<P> {}

impl<P: Send + Sync + 'static> Plans<P> {
    pub fn find(project: &Project, view: u32) -> Option<&P> {
        project.parts.get::<Self>().ok()?.0.get(&view)
    }

    pub fn find_mut(project: &mut Project, view: u32) -> Option<&mut P> {
        project.parts.get_or_default::<Self>().0.get_mut(&view)
    }

    pub fn insert(project: &mut Project, view: u32, plan: P) {
        project.parts.get_or_default::<Self>().0.insert(view, plan);
    }

    pub fn remove(project: &mut Project, view: u32) -> Option<P> {
        project.parts.get_or_default::<Self>().0.remove(&view)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub struct MergeCounts {
    pub added: usize,
    pub changed: usize,
    pub conflicts: usize,
    pub unresolved: usize,
    pub removed: usize,
}

impl MergeCounts {
    fn of<'a, I: 'a>(items: impl IntoIterator<Item = &'a Item<I>>) -> Self {
        let mut counts = Self::default();
        for item in items {
            *match item.kind {
                MergeKind::Added => &mut counts.added,
                MergeKind::Changed => &mut counts.changed,
                MergeKind::Conflict => &mut counts.conflicts,
                MergeKind::Removed => &mut counts.removed,
            } += 1;
            counts.unresolved += usize::from(item.choice == MergeChoice::Unresolved);
        }
        counts
    }
}

/// A line above the plan, with more about it when the mouse is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MergeNotice {
    pub text: String,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MergeGroup {
    pub id: u32,
    pub label: String,
    pub included: bool,
    pub counts: MergeCounts,
}

/// The answer of `<editor>/merge/state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MergeState {
    pub run: u32,
    pub summary: String,
    pub notices: Vec<MergeNotice>,
    pub groups: Vec<MergeGroup>,
    /// Conflicts in ticked files that nothing was chosen for. It can't be applied before that.
    pub unresolved: usize,
}

/// For `<editor>/merge/apply`: the analysis that is applied.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfMerge {
    pub view: u32,
    pub run: u32,
}

/// `<editor>/merge/choose`
#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChooseMerge {
    pub view: u32,
    pub run: u32,
    /// Null for all conflicts.
    pub items: Option<Vec<u32>>,
    pub choice: MergeChoice,
}

/// `<editor>/merge/include`: ticks or unticks a file.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct IncludeMerge {
    pub view: u32,
    pub run: u32,
    pub group: u32,
    pub included: bool,
}

/// The arguments of the list `<editor>/merge`: the items of a file.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct MergeRows {
    pub view: u32,
    pub run: u32,
    pub group: u32,
    pub filter: MergeFilter,
}

impl MergeRows {
    pub fn parse(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
    }
}

/// What it is, what is chosen at first, and the item itself.
pub type NewItem<I> = (MergeKind, MergeChoice, I);

impl<G, I> Plan<G, I> {
    /// Files without a difference aren't part of it.
    pub fn new(project: &Project, source: String, files: Vec<(G, Vec<NewItem<I>>)>) -> Self {
        let group = |(of, items): (G, Vec<NewItem<I>>)| {
            // Not more than there is memory for
            let ids = project.ids(u32::try_from(items.len()).unwrap_or(u32::MAX));
            let items = ids.zip(items).map(|(id, (kind, choice, of))| Item { id, kind, choice, of });
            Group { id: project.new_id(), is_included: true, of, items: items.collect() }
        };
        let groups = files.into_iter().filter(|(_, items)| !items.is_empty()).map(group).collect();
        Self { run: project.new_id(), source, groups }
    }

    pub fn group(&self, id: u32) -> Option<&Group<G, I>> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn counts(&self) -> MergeCounts {
        MergeCounts::of(self.groups.iter().flat_map(|group| &group.items))
    }

    pub fn unresolved(&self) -> usize {
        let included = self.groups.iter().filter(|group| group.is_included).flat_map(|group| &group.items);
        included.filter(|item| item.choice == MergeChoice::Unresolved).count()
    }

    pub fn state(
        &self,
        summary: String,
        notices: Vec<MergeNotice>,
        mut label: impl FnMut(&G, &MergeCounts) -> Result<String>,
    ) -> Result<MergeState> {
        let groups = self.groups.iter().map(|group| {
            let counts = MergeCounts::of(&group.items);
            Ok(MergeGroup { id: group.id, label: label(&group.of, &counts)?, included: group.is_included, counts })
        });
        Ok(MergeState {
            run: self.run,
            summary,
            notices,
            groups: groups.collect::<Result<_>>()?,
            unresolved: self.unresolved(),
        })
    }

    pub fn include(&mut self, group: u32, is_included: bool) {
        if let Some(group) = self.groups.iter_mut().find(|other| other.id == group) {
            group.is_included = is_included;
        }
    }

    pub fn choose(&mut self, items: Option<&[u32]>, choice: MergeChoice) -> Result<()> {
        // Invalid bulk decisions must not change a prefix of the selection.
        let selected = items.map(|items| items.iter().copied().collect::<HashSet<_>>());
        let applies =
            |item: &Item<I>| selected.as_ref().map_or(item.kind == MergeKind::Conflict, |ids| ids.contains(&item.id));
        if let Some(ids) = &selected {
            let mut found = 0;
            for item in self.groups.iter().flat_map(|group| &group.items).filter(|item| applies(item)) {
                found += 1;
                if choice == MergeChoice::Unresolved && item.kind != MergeKind::Conflict {
                    return Err(AppError::invalid("Only a conflict can be left open"));
                }
            }
            if found != ids.len() {
                return Err(AppError::invalid("The merge item is no longer available"));
            }
        }
        for item in self.groups.iter_mut().flat_map(|group| &mut group.items).filter(|item| applies(item)) {
            item.choice = choice;
        }
        Ok(())
    }

    /// The items of a file that pass a filter.
    pub fn rows(&self, args: &MergeRows) -> Vec<u32> {
        let items = self.group(args.group).map(|group| group.items.as_slice()).unwrap_or_default();
        items.iter().filter(|item| item.passes(args.filter)).map(|item| item.id).collect()
    }

    pub fn item(&self, group: u32, id: u32) -> Option<&Item<I>> {
        let items = &self.group(group)?.items;
        // They have ids in a row
        items.get(id.checked_sub(items.first()?.id)? as usize)
    }

    /// What is taken over from the other side.
    pub fn taken(&self) -> impl Iterator<Item = (&G, &Item<I>)> {
        let included = self.groups.iter().filter(|group| group.is_included);
        let items = included.flat_map(|group| group.items.iter().map(move |item| (&group.of, item)));
        items.filter(|(_, item)| item.choice == MergeChoice::Theirs)
    }

    /// Conflicts in ticked files that keep what is here.
    pub fn kept(&self) -> usize {
        let included = self.groups.iter().filter(|group| group.is_included).flat_map(|group| &group.items);
        included.filter(|item| item.kind == MergeKind::Conflict && item.choice == MergeChoice::Mine).count()
    }
}

/// The files of another project of the same game, as they are on the disk. One that isn't open is opened for as long as the
/// answer is there.
pub fn other_project(cx: &TaskContext, guid: &str) -> Result<ProjectModel> {
    let projects = cx.shared().get::<Projects>();
    let descriptor = projects.descriptor(guid)?.clone();
    let own = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.clone()))?;
    if own.project_guid == descriptor.project_guid {
        return Err(AppError::invalid("A project can't be merged with itself"));
    }
    if own.project_type != descriptor.project_type {
        let (own, other) = (own.project_type, descriptor.project_type);
        return Err(AppError::invalid(format!("The other project is one of {other} instead of {own}")));
    }
    let open = projects
        .id_of(guid)
        .map(|id| cx.host().read_project(id, |project| project.parts.get::<ProjectModel>().cloned()));
    // It can be closed at this moment
    if let Some(Ok(model)) = open {
        return Ok(model);
    }
    prepare_oodle(Path::new(&descriptor.data_path), cx.shared());
    let settings = cx.shared().get::<Settings>();
    let (model, warnings) = ProjectModel::open(&descriptor, &settings, &text(cx.shared()), |_| cx.check())?;
    for warning in warnings {
        tracing::warn!("{}: {}", descriptor.project_name, warning.message);
    }
    Ok(model)
}

/// The root of a mod and only its files, without those of the game. The user can have picked the root or up to two folders
/// further in: it is the first one for which `is_root` says so. `None` when it is none of them.
pub fn mod_folder(
    path: &Path,
    text: &Text,
    is_root: impl Fn(&ProjectFiles) -> bool,
) -> Result<Option<(PathBuf, ProjectFiles)>> {
    let options = OpenOptions { prefer_loose: false, dictionaries: PathBuf::new(), text: text.clone() };
    for folder in path.ancestors().take(3).filter(|folder| !folder.as_os_str().is_empty()) {
        let descriptor = Descriptor {
            project_type: ProjectType::Undefined,
            project_path: folder.to_string_lossy().into_owned(),
            ..Descriptor::default()
        };
        let (files, _) = ProjectFiles::open(&descriptor, &options, |_, _| Ok(()))?;
        if is_root(&files) {
            return Ok(Some((folder.to_path_buf(), files)));
        }
    }
    Ok(None)
}

/// The refusal of a choice for a plan that isn't the last one any more.
pub fn is_outdated(project: &Project) -> AppError {
    AppError::refused(project.shared.get::<Localization>().get("MERGE_Outdated"))
}

pub mod alignment;
pub mod editor;
pub mod source;
