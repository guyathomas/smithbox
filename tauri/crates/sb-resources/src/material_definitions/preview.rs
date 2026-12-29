//! Per-project changes for the Material Editor and the model loaders.
//! The resource pools consume a batch once. Each open Model Editor view
//! also checks the last revision of its own FLVER's materials.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use sb_contract::{event::MaterialsChanged, DocId, Event, Part, Project};
use sb_io::encoding::to_lower_invariant;
use sb_settings::Settings;

const SETTLE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct MaterialPreview {
    pending: BTreeMap<DocId, BTreeSet<String>>,
    saved: BTreeSet<String>,
    last_edit: Option<Instant>,
    revision: u64,
    published: HashMap<String, u64>,
}

impl Part for MaterialPreview {}

fn enabled(project: &Project) -> bool {
    project.shared.get::<Settings>().material_editor.MaterialEditor_Live_Preview
}

impl MaterialPreview {
    /// Both names of a rename matter, including when the step is undone.
    pub fn queue(project: &mut Project, names: BTreeSet<(DocId, String)>) {
        if names.is_empty() {
            return;
        }
        let preview = project.parts.get_or_default::<Self>();
        for (doc, name) in names {
            let name = to_lower_invariant(&name);
            // A newer edit of the same material may precede the save event's redraw.
            preview.saved.remove(&name);
            preview.pending.entry(doc).or_default().insert(name);
        }
        preview.last_edit = Some(Instant::now());
        if enabled(project) {
            project.emit(Event::MaterialsChanged(MaterialsChanged { project: project.id, saved: false }));
        }
    }

    /// Only for a binder that was written successfully and is still current.
    pub fn saved(project: &mut Project, doc: DocId) {
        let Ok(preview) = project.parts.get_mut::<Self>() else { return };
        let Some(names) = preview.pending.remove(&doc) else { return };
        // A newly opened model must see the saved definitions even when no
        // map or model panel existed to receive the event.
        preview.publish(&names);
        preview.saved.extend(names);
        project.emit(Event::MaterialsChanged(MaterialsChanged { project: project.id, saved: true }));
    }

    /// A capture skips the settle delay, but respects the live preview switch.
    pub fn flush(project: &mut Project, capture: bool) -> BTreeSet<String> {
        let live = enabled(project);
        let Ok(preview) = project.parts.get_mut::<Self>() else { return BTreeSet::new() };
        preview.take(live, capture, Instant::now())
    }

    fn take(&mut self, live: bool, capture: bool, now: Instant) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if live && (capture || self.last_edit.is_some_and(|last| now.duration_since(last) >= SETTLE)) {
            names.extend(std::mem::take(&mut self.pending).into_values().flatten());
            self.last_edit = None;
            self.publish(&names);
        }
        names.append(&mut self.saved);
        names
    }

    fn publish(&mut self, names: &BTreeSet<String>) {
        if !names.is_empty() {
            self.revision += 1;
            for name in names {
                self.published.insert(name.clone(), self.revision);
            }
        }
    }

    /// Only edits to a material used by this model should rebuild its geometry.
    pub fn revision<'a>(project: &Project, paths: impl Iterator<Item = &'a str>) -> u64 {
        let Ok(preview) = project.parts.get::<Self>() else { return 0 };
        if preview.published.is_empty() {
            return 0;
        }
        paths.map(|path| preview.version(super::shader_name(path))).max().unwrap_or(0)
    }

    pub fn version(&self, short_name: &str) -> u64 {
        self.published.get(&to_lower_invariant(short_name)).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_contract::{ProjectId, Shared};

    #[test]
    fn batches_stop_at_the_last_edit_and_only_matching_models_advance() {
        let mut project = Project::new(ProjectId(1), Shared::default());
        let queue = |p: &mut Project, name: &str| {
            MaterialPreview::queue(p, BTreeSet::from([(DocId(1), name.to_owned())]));
        };
        queue(&mut project, "Glow");
        queue(&mut project, "gLOW");
        queue(&mut project, "Rock");
        let preview = project.parts.get_mut::<MaterialPreview>().unwrap();
        let due = preview.last_edit.unwrap() + SETTLE;
        assert!(preview.take(true, false, due - Duration::from_millis(1)).is_empty());
        let names = preview.take(true, false, due);
        assert_eq!(names, BTreeSet::from(["glow".to_owned(), "rock".to_owned()]));
        assert!(preview.take(true, false, due).is_empty());
        let revision = |p: &Project, path: &str| MaterialPreview::revision(p, [path].into_iter());
        assert_eq!(revision(&project, r"N:\mtd\GLOW.mtd"), 1);
        assert_eq!(revision(&project, "matbin/body.matbin"), 0);
        queue(&mut project, "ROCK");
        assert_eq!(MaterialPreview::flush(&mut project, true), BTreeSet::from(["rock".to_owned()]));
        assert_eq!(revision(&project, "glow.mtd"), 1);
        assert_eq!(revision(&project, r"N:\matbin\rock.matbin"), 2);
        assert_eq!(revision(&Project::new(ProjectId(2), project.shared.clone()), "Rock.matbin"), 0);
    }
}
