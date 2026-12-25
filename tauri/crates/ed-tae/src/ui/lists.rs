//! The lists of sources, time acts and animations (`TimeActSourceWindow.cs`, `TimeActSelectionWindow.cs`,
//! `TimeActAnimationSelectionWindow.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::names::culture_order;
use sb_project::project_model::{AliasType, Aliases, ProjectModel};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::tae_data::{Animation, SourceKind, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::actions::removed_animations;
use crate::tae_edit::{TimeActView, TimeActViews};

pub(super) fn register(r: &mut Registry) {
    r.list("tae/sources", Arc::new(SourceList));
    r.list("tae/time-acts", Arc::new(TimeActList));
    r.list("tae/animations", Arc::new(AnimationList));
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    /// Only for the sources.
    kind: SourceKind,
    filter: String,
    exact: bool,
}

impl ListArgs {
    fn of(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
    }

    fn view<'a>(&self, project: &'a Project) -> Result<&'a TimeActView> {
        project.parts.get::<TimeActViews>()?.get(self.view)
    }

    fn filter(&self) -> Filter {
        Filter::parse(&self.filter, self.exact)
    }
}

/// These lists have one selected row.
fn chosen(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}

fn row(id: u32, is_selected: bool, vanilla: VanillaStatus, cells: Vec<String>) -> ListRow {
    ListRow { vanilla, selected: is_selected, active: is_selected, ..ListRow::new(id, cells) }
}

fn star(is_unsaved: bool) -> String {
    if is_unsaved { "*" } else { "" }.to_owned()
}

fn aliases(project: &Project) -> Result<&Aliases> {
    Ok(&project.parts.get::<ProjectModel>()?.aliases)
}

/// `tae/sources`, with `{ view, kind }`: those of one tab, by name. Cells: the name, its alias, a star when it isn't saved, and
/// the number of another view that has it open.
struct SourceList;

/// A behbnd is a character's, so it has the character's alias.
pub(super) fn source_alias<'a>(aliases: &'a Aliases, source: &TimeActSource) -> &'a str {
    let of = match source.rules.kind {
        SourceKind::Asset => AliasType::Assets,
        SourceKind::Character | SourceKind::Behavior => AliasType::Characters,
    };
    aliases.name(of, &source.name).unwrap_or_default()
}

impl ListSource for SourceList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = ListArgs::of(args)?;
        let (aliases, filter) = (aliases(project)?, args.filter());
        let banks = project.parts.get::<TimeActBanks>()?;
        let is_match = |source: &&TimeActSource| {
            filter.matches(&Candidate::new(&source.name).alias(source_alias(aliases, source)))
        };
        let mut sources: Vec<_> = banks.sources(args.kind).filter(is_match).collect();
        sources.sort_by(|a, b| culture_order(&a.name, &b.name));
        let docs = banks.sources(args.kind).filter_map(|source| Some(source.open()?.doc)).collect();
        Ok(ListContent { rows: sources.into_iter().map(|source| source.uid).collect(), docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = ListArgs::of(args)?;
        let shown = args.view(project)?.source();
        let aliases = aliases(project)?;
        let (banks, views) = (project.parts.get::<TimeActBanks>()?, project.parts.get::<TimeActViews>()?);
        let line = |id: &u32| {
            let Ok(source) = banks.source(*id) else { return ListRow::gone(*id) };
            let other = views.view_of(*id).filter(|view| *view != args.view);
            let cells = vec![
                source.name.clone(),
                source_alias(aliases, source).to_owned(),
                star(source.is_unsaved()),
                other.map(|view| view.to_string()).unwrap_or_default(),
            ];
            row(*id, shown == Some(*id), VanillaStatus::None, cells)
        };
        Ok(ids.iter().map(line).collect())
    }

    /// A source that another view has open is shown there.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = ListArgs::of(args)?.view;
        chosen(&selection).map_or(Ok(()), |source| TimeActViews::select_source(project, view, source).map(drop))
    }
}

/// `tae/time-acts`, with `{ view }`: those of the source that the view shows, in the order of their categories. Cells: the name,
/// its alias, a star when it isn't saved, how many animations it has (empty when it can't be read), and how many of the game's
/// it lacks.
struct TimeActList;

/// They are stored for each character: `a000` of `c0000` as `c0000_000`.
fn time_act_alias<'a>(aliases: &'a Aliases, source: &TimeActSource, entry: &TimeActEntry) -> &'a str {
    let number = entry.file.name.get(1..).unwrap_or_default();
    aliases.name(AliasType::TimeActs, &format!("{}_{number}", source.name)).unwrap_or_default()
}

fn source_of<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<&'a TimeActSource>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    Ok(args.view(project)?.source().and_then(|source| banks.source(source).ok()))
}

impl ListSource for TimeActList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = ListArgs::of(args)?;
        let Some(source) = source_of(project, &args)? else { return Ok(ListContent::default()) };
        let (aliases, filter) = (aliases(project)?, args.filter());
        let is_match = |entry: &&TimeActEntry| {
            filter.matches(&Candidate::new(&entry.file.name).alias(time_act_alias(aliases, source, entry)))
        };
        let rows = source.entries().iter().filter(is_match).map(|entry| entry.uid).collect();
        Ok(ListContent { rows, docs: source.open().map(|open| open.doc).into_iter().collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = ListArgs::of(args)?;
        let shown = args.view(project)?.entry();
        let aliases = aliases(project)?;
        let source = source_of(project, &args)?;
        let line = |id: &u32| {
            let found = source.and_then(|source| Some((source, source.entry(*id)?)));
            let Some((source, entry)) = found else { return ListRow::gone(*id) };
            let count = entry.time_act.as_ref().map(|time_act| time_act.animations.len().to_string());
            let cells = vec![
                entry.file.name.clone(),
                time_act_alias(aliases, source, entry).to_owned(),
                star(entry.is_unsaved()),
                count.unwrap_or_default(),
                removed_animations(source, entry).len().to_string(),
            ];
            row(*id, shown == Some(*id), source.entry_status(entry), cells)
        };
        Ok(ids.iter().map(line).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = ListArgs::of(args)?.view;
        chosen(&selection).map_or(Ok(()), |entry| TimeActViews::select_time_act(project, view, Some(entry)))
    }
}

/// `tae/animations`, with `{ view }`: those of the time act that the view shows, as they are in the file. Cells: the name, its
/// alias, a star when a file was imported for it that isn't saved yet, its ID, and the one that links use.
struct AnimationList;

fn entry_of<'a>(project: &'a Project, args: &ListArgs) -> Result<Option<(&'a TimeActSource, &'a TimeActEntry)>> {
    let entry = args.view(project)?.entry();
    let source = source_of(project, args)?;
    Ok(source.and_then(|source| Some((source, source.entry(entry?)?))))
}

/// The animations of the view's time act that a filter leaves.
pub(super) fn listed(project: &Project, view: u32, filter: &str, exact: bool) -> Result<Vec<u32>> {
    let args = ListArgs { view, filter: filter.to_owned(), exact, ..ListArgs::default() };
    let Some((source, entry)) = entry_of(project, &args)? else { return Ok(Vec::new()) };
    let (aliases, filter) = (aliases(project)?, args.filter());
    let is_match = |animation: &&Arc<Animation>| {
        let name = source.animation_name(entry, animation);
        let alias = aliases.animation(Some(&source.name), &name).unwrap_or_default();
        filter.matches(&Candidate::new(&name).alias(alias))
    };
    let animations = entry.time_act.iter().flat_map(|time_act| &time_act.animations);
    Ok(animations.filter(|animation| filter.is_empty() || is_match(animation)).map(|animation| animation.uid).collect())
}

impl ListSource for AnimationList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = ListArgs::of(args)?;
        let open = source_of(project, &args)?.and_then(TimeActSource::open);
        let rows = listed(project, args.view, &args.filter, args.exact)?;
        Ok(ListContent { rows, docs: open.map(|open| open.doc).into_iter().collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = ListArgs::of(args)?;
        let shown = args.view(project)?.animation();
        let aliases = aliases(project)?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let line = |id: &u32| {
            let Ok((source, entry, animation)) = banks.find_animation(*id) else { return ListRow::gone(*id) };
            let name = source.animation_name(entry, animation);
            let alias = aliases.animation(Some(&source.name), &name).unwrap_or_default().to_owned();
            let full_id = entry.full_id(source.rules, animation);
            let is_imported = source.pending().contains_key(&full_id);
            let status = source.animation_status(entry, animation);
            let cells = vec![name, alias, star(is_imported), animation.data.id.to_string(), full_id.to_string()];
            row(*id, shown == Some(*id), status, cells)
        };
        Ok(ids.iter().map(line).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = ListArgs::of(args)?.view;
        chosen(&selection).map_or(Ok(()), |animation| TimeActViews::select_animation(project, view, Some(animation)))
    }
}
