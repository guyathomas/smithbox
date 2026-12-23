//! A Map Editor whose maps are lists of numbers.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::*;
use sb_edit::*;
use sb_settings::Localization;
use sb_viewport::Selection;

pub const HISTORY: HistoryId = HistoryId { editor: "map", view: 0 };
pub const OBJECTS_PER_MAP: usize = 3;
const NAMES: [&str; 3] = ["m10_00_00_00", "m11_00_00_00", "m12_00_00_00"];

#[derive(Default)]
pub struct Maps {
    pub docs: Vec<DocId>,
    /// Object 0 to 2 are in the first map.
    pub values: [i32; 9],
    pub selection: Selection,
    pub refused: Option<String>,
}
impl Part for Maps {}

pub fn maps(project: &mut Project) -> &mut Maps {
    project.parts.get_or_default()
}

struct MapEditor;
impl Editor for MapEditor {
    fn id(&self) -> &'static str {
        "map"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn reveal(&self, project: &mut Project, _: u32, objects: &[u32]) {
        let change = maps(project).selection.set(objects.iter().copied());
        assert!(!change.is_empty(), "the tests always move it");
    }
    fn refuse(&self, project: &Project, _: HistoryId) -> Option<String> {
        project.parts.get::<Maps>().ok()?.refused.clone()
    }
}

/// Like the program, with the English texts.
fn shared() -> Shared {
    static FOLDERS: AtomicU32 = AtomicU32::new(0);
    let name = format!("sb-viewport-{}-{}", std::process::id(), FOLDERS.fetch_add(1, Relaxed));
    let folder = std::env::temp_dir().join(name);
    let shared = Shared::default();
    sb_settings::load_from(&shared, &folder);
    let _ = std::fs::remove_dir_all(folder);
    assert_eq!(shared.get::<Localization>().format("MAP_History_Compound", &[&"a", &1]), "a (+1 more)");
    shared
}

/// Runs something in a project with three maps, with the texts of the program.
pub fn with_maps(run: impl FnOnce(&mut Project)) {
    let mut registry = Registry::default();
    sb_edit::register(&mut registry);
    registry.editor(Arc::new(MapEditor));
    let host = Host::new(shared(), registry);
    let project = host.add_project(|project| {
        project.parts.insert(Maps::default());
        Ok(())
    });
    let edit = |project: &mut Project| {
        for name in NAMES {
            let doc = project.open_doc(DocKey::new("map", name), UnsavedRule::Differs)?;
            maps(project).docs.push(doc);
        }
        project.take_events();
        run(project);
        Ok(())
    };
    host.edit_project(project.unwrap(), edit).unwrap();
}

/// Sets some numbers and selects their objects. Like some actions of the Map Editor it only knows its whole name once it
/// ran. It reads the old values when it runs, so they are only right if a compound undoes the last action first.
#[derive(Default)]
pub struct SetValues {
    pub name: String,
    pub sets: Vec<(usize, i32)>,
    /// It doesn't say which maps it changed.
    pub is_vague: bool,
    pub selects: bool,
    pub old: Vec<i32>,
    pub selected_before: Vec<u32>,
}

impl SetValues {
    pub fn new(name: &str, sets: &[(usize, i32)]) -> Self {
        Self { name: name.to_owned(), sets: sets.to_vec(), ..Self::default() }
    }

    fn changes(&self, project: &mut Project, select: Vec<u32>) -> Changes {
        if self.is_vague {
            return Changes::default();
        }
        let docs = &maps(project).docs;
        Changes {
            docs: self.sets.iter().map(|(object, _)| docs[object / OBJECTS_PER_MAP]).collect(),
            ids: ChangedIds::These(self.objects()),
            reveal: self.selects.then_some(Reveal { editor: "map", view: 0, objects: select }),
        }
    }

    fn objects(&self) -> Vec<u32> {
        self.sets.iter().map(|(object, _)| *object as u32).collect()
    }
}

impl Action for SetValues {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let maps = maps(project);
        assert_eq!(redo, !self.old.is_empty(), "every action is told whether it ran before");
        if !redo {
            self.selected_before = maps.selection.iter().collect();
        }
        if self.sets.iter().any(|(object, _)| *object >= maps.values.len()) {
            return Err(AppError::not_found("no such object"));
        }
        let old =
            self.sets.iter().map(|(object, value)| std::mem::replace(&mut maps.values[*object], *value)).collect();
        if !redo {
            self.old = old;
        }
        Ok(self.changes(project, self.objects()))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        for ((object, _), old) in self.sets.iter().zip(&self.old).rev() {
            maps(project).values[*object] = *old;
        }
        Ok(self.changes(project, self.selected_before.clone()))
    }

    fn describe(&self) -> Description {
        Description::new(if self.old.is_empty() { self.name.clone() } else { format!("{} (done)", self.name) })
    }
}

/// The names of the steps to undo and to redo, the next one first.
pub fn names(project: &Project) -> [Vec<String>; 2] {
    let steps = project.steps(HISTORY);
    [steps.undo, steps.redo].map(|steps| steps.into_iter().map(|step| step.name).collect())
}

/// Whether the page was told to read the history again since the project had this version. C#: the `Version` of the
/// stack went up.
pub fn is_announced(project: &mut Project, version: u32) -> bool {
    let is_history = |event: &Event| matches!(event, Event::ViewChanged(view) if view.change == ViewChange::History);
    project.take_events().iter().any(is_history) || project.steps(HISTORY).version > version
}
