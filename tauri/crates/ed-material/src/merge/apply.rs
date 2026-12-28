use std::collections::{HashMap, HashSet};

use sb_contract::{DocId, Project, Result};
use sb_core::merge::editor::EditorPlan;
use sb_core::merge::MergeChoice;
use sb_edit::Edit;
use sb_settings::Localization;

use super::{engine, Materials, Mode, Target};
use crate::bank::{MaterialBank, MaterialFile};
use crate::edit::{follow_name, history, is_file_name, EditMaterials, FileChange, MaterialViews};
use crate::material::{
    check, is_blank, name_key, same_name, with_short_name, Change, Material, MaterialSource, Severity,
};

/// Treat a changed key, moved file, or edit since the review as a stale target.
fn live(bank: &MaterialBank, target: &Target) -> Option<u32> {
    let mine = target.mine.as_ref()?;
    let (binder, file, content) = bank.material(mine.id?).ok()?;
    (binder.path.as_str() == mine.binder.as_ref() && file.key == mine.key && content.is_same(&mine.material))
        .then_some(file.id)
}

#[derive(Default)]
struct Edits {
    changes: Vec<FileChange>,
    inserts: Vec<FileChange>,
    deletes: Vec<FileChange>,
    stale: usize,
    blocked: usize,
    next: HashMap<DocId, usize>,
    added: HashSet<(MaterialSource, Vec<u16>)>,
}

impl Edits {
    fn add(&mut self, project: &Project, bank: &MaterialBank, target: &Target, mut result: Material) {
        let file = target.file();
        let source = file.source();
        let binder = target.destination.and_then(|doc| bank.binder(doc)).filter(|binder| binder.source == source);
        let Some((binder, template)) = binder.and_then(|binder| {
            binder.files().iter().find(|file| file.material().is_some()).map(|template| (binder, template))
        }) else {
            self.blocked += 1;
            return;
        };
        let wanted = file.name();
        if is_blank(wanted) || !is_file_name(wanted) {
            self.blocked += 1;
            return;
        }
        let mut name = wanted.to_owned();
        let mut number = 2;
        while bank.is_name_taken(source, &name) || self.added.contains(&(source, name_key(&name))) {
            if target.mode != Mode::AddNumbered {
                self.stale += 1;
                return;
            }
            name = format!("{wanted}_{number}");
            number += 1;
        }
        self.added.insert((source, name_key(&name)));
        if name != wanted {
            for change in follow_name(&result, wanted, &name) {
                result.change(&change);
            }
        }
        let same = same_name(&file.binder.replace('\\', "/"), binder.path.as_str());
        let style = if same { &file.key } else { &template.key };
        let key = with_short_name(style, &name);
        let index = self.next.entry(binder.doc).or_insert(binder.files().len());
        let new = MaterialFile::new(project.new_id(), key.into(), result);
        self.inserts.push(FileChange::Insert(binder.doc, *index, new));
        *index += 1;
    }
}

pub(super) fn apply(project: &mut Project, view: u32, plan: &EditorPlan<Materials>) -> Result<Vec<String>> {
    project.parts.get::<MaterialViews>()?.get(view)?;
    let bank = project.parts.get::<MaterialBank>()?;
    let mut edits = Edits::default();
    let mut affected = HashSet::new();
    for group in plan.groups.iter().filter(|group| group.is_included) {
        let target = &group.of.target;
        if target.theirs.is_none() {
            if group.items.iter().any(|entry| entry.choice == MergeChoice::Theirs) {
                if let Some(file) = live(bank, target).filter(|id| affected.insert(*id)) {
                    edits.deletes.push(FileChange::Remove(file));
                } else {
                    edits.stale += 1;
                }
            }
            continue;
        }
        let Some(result) = engine::result(group) else { continue };
        if check(&result).iter().any(|finding| finding.severity == Severity::Error) {
            edits.blocked += 1;
        } else if target.adds() {
            edits.add(project, bank, target, result);
        } else if let Some(file) = live(bank, target).filter(|id| affected.insert(*id)) {
            if !bank.material(file)?.2.is_same(&result) {
                edits.changes.push(FileChange::Content(file, Change::Content(Box::new(result))));
            }
        } else {
            edits.stale += 1;
        }
    }
    let words = project.shared.get::<Localization>();
    let message = words.format(
        "MAT_Merge_Applied",
        &[&edits.changes.len(), &edits.inserts.len(), &edits.deletes.len(), &edits.stale, &edits.blocked],
    );
    // Insertion indices refer to the original order. Delete after all insertions.
    edits.changes.append(&mut edits.inserts);
    edits.changes.append(&mut edits.deletes);
    if !edits.changes.is_empty() {
        let action = EditMaterials::new(words.get("MAT_Merge_Header"), edits.changes);
        project.execute(history(view), Box::new(action))?;
    }
    Ok(vec![message])
}
