//! MaterialMerge.cs. Compare against game materials, review whole materials or entries independently
//! and put all approved changes in one history step.
mod apply;
mod engine;
mod source;

use std::sync::Arc;

use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{Analyse, Control, Details, Driver, EditorAnalysis, EditorGroup, EditorPlan};
use sb_core::merge::{MergeChoice, MergeNotice};
use sb_settings::{settings::localization::Argument, Localization};

use crate::bank::MaterialBank;
use crate::edit::MaterialViews;
use crate::material::{check, EntryList, Field, Material, MaterialSource, Severity};

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "material", Materials);
}

pub(crate) struct Materials;
type Analysis = EditorAnalysis<Materials>;
type Group = EditorGroup<Materials>;

#[derive(Clone)]
struct Record {
    binder: Arc<str>,
    key: Arc<str>,
    display_name: Option<String>,
    id: Option<u32>,
    material: Arc<Material>,
}

impl Record {
    fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or_else(|| sb_core::merge::source::parts(&self.key).0)
    }

    fn source(&self) -> MaterialSource {
        self.material.source()
    }
}

#[derive(Clone)]
struct Destination {
    doc: DocId,
    path: String,
    source: MaterialSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Merge,
    Theirs,
    AddNumbered,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Self::Merge => "Merge",
            Self::Theirs => "Theirs",
            Self::AddNumbered => "AddNumbered",
        }
    }
}

#[derive(Clone)]
pub(crate) struct Target {
    vanilla: Option<Arc<Material>>,
    mine: Option<Record>,
    theirs: Option<Record>,
    destinations: Arc<[Destination]>,
    destination: Option<DocId>,
    included: bool,
    name_taken: bool,
    can_combine: bool,
    mode: Mode,
    reason: Option<&'static str>,
}

impl Target {
    fn file(&self) -> &Record {
        self.theirs.as_ref().or(self.mine.as_ref()).expect("at least one side of a difference")
    }

    fn modes(&self) -> impl Iterator<Item = Mode> {
        std::iter::once(Mode::Merge)
            .chain(self.can_combine.then_some(Mode::Theirs))
            .chain(self.name_taken.then_some(Mode::AddNumbered))
    }

    fn destinations(&self) -> impl Iterator<Item = &Destination> {
        self.destinations.iter().filter(|dest| dest.source == self.file().source())
    }

    fn adds(&self) -> bool {
        self.mine.is_none() || self.mode == Mode::AddNumbered
    }
}

#[derive(Clone)]
pub(crate) enum Part {
    Whole,
    Header(Field),
    Entry(EntryList, String),
}

impl Driver for Materials {
    type Target = Target;
    type Change = Part;

    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<Analysis> {
        source::analyse(cx, args)
    }

    fn prepare(_: &TaskContext, _: &EditorPlan<Self>) -> Result<()> {
        // Material binders are open for the lifetime of the editor.
        Ok(())
    }

    fn apply(project: &mut Project, view: u32, plan: &EditorPlan<Self>) -> Result<Vec<String>> {
        apply::apply(project, view, plan)
    }

    fn select(project: &mut Project, view: u32, target: &Target, _: &Part) -> Result<()> {
        let bank = project.parts.get::<MaterialBank>()?;
        if let Some(id) = target.mine.as_ref().and_then(|file| file.id) {
            let (binder, _, _) = bank.material(id)?;
            let (source, doc) = (binder.source, binder.doc);
            MaterialViews::update(project, view, |v| v.select_file(source, doc, id))?;
        } else if let Some(doc) = target.destination {
            MaterialViews::update(project, view, |v| v.select_binder(target.file().source(), doc))?;
        }
        Ok(())
    }

    fn include(target: &Target) -> bool {
        target.included
    }

    fn details(project: &Project, group: &Group) -> Result<Details> {
        let words = project.shared.get::<Localization>();
        let mut details = Details::default();
        let mut notice = |text: String, details_text: &str| {
            details.notices.push(MergeNotice { text, details: details_text.to_owned() });
        };
        let target = &group.of.target;
        // The C# detail grid also shows differences inside whole-file replacements, read-only.
        if let (false, Some(mine), Some(theirs)) = (target.can_combine, &target.mine, &target.theirs) {
            details.comparisons = engine::entries(
                target.vanilla.as_deref(),
                &mine.material,
                &theirs.material,
                sb_core::merge::MergeConflicts::KeepMine,
            )
            .into_iter()
            .map(|(_, _, row)| (row.name, row.values))
            .collect();
        }
        if let Some(reason) = target.reason {
            notice(words.get(reason).to_owned(), "");
        }
        if let Some(mine) = target.mine.as_ref().filter(|_| target.name_taken) {
            notice(words.format("MAT_Merge_Name_Taken", &[&mine.name(), &mine.binder.as_ref()]), &mine.key);
        }
        if target.can_combine || target.name_taken {
            let options = target
                .modes()
                .map(|mode| {
                    let key = mode.key();
                    (key.to_owned(), words.get(&format!("MAT_Merge_Choice_{key}")).to_owned())
                })
                .collect();
            details.controls.push(Control {
                key: "mode".into(),
                label: words.get("MAT_Merge_Column_Choice").into(),
                value: target.mode.key().into(),
                options,
            });
        }
        if target.adds() {
            if let Some(doc) = target.destination {
                details.controls.push(Control {
                    key: "binder".into(),
                    label: words.format("MAT_Merge_Target_Binder", &[&target.file().source().name()]),
                    value: doc.0.to_string(),
                    options: target.destinations().map(|dest| (dest.doc.0.to_string(), dest.path.clone())).collect(),
                });
            } else {
                notice(words.get("MAT_Merge_No_Binder").to_owned(), "");
            }
        }
        if let Some(result) = engine::result(group) {
            let findings = check(&result);
            if findings.iter().any(|item| item.severity == Severity::Error) {
                notice(words.get("MAT_Merge_Blocked").to_owned(), "");
            }
            for finding in findings {
                let args: Vec<_> = finding.args.iter().map(|arg| arg as &dyn Argument).collect();
                notice(words.format(&format!("MAT_Check_{}", finding.code), &args), &finding.target);
            }
        }
        Ok(details)
    }

    fn set_option(group: &mut Group, key: &str, value: &str) -> Result<()> {
        let target = &mut group.of.target;
        let invalid = || AppError::invalid("Unavailable material merge option");
        match key {
            "mode" => {
                let mode = target.modes().find(|mode| mode.key() == value).ok_or_else(invalid)?;
                target.mode = mode;
                group.is_included = true;
                if !target.can_combine && mode == Mode::Merge {
                    group.items[0].choice = MergeChoice::Theirs;
                }
            }
            "binder" if target.adds() => {
                let doc = target.destinations().find(|dest| dest.doc.0.to_string() == value).map(|d| d.doc);
                target.destination = Some(doc.ok_or_else(invalid)?);
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    fn entry_chosen(group: &mut Group, all: bool, choice: MergeChoice) {
        let target = &mut group.of.target;
        target.mode = Mode::Merge;
        if all && !target.name_taken {
            group.is_included = target.can_combine || choice == MergeChoice::Theirs;
        }
    }
}
