pub mod capture;

use std::collections::HashSet;
use std::sync::Arc;

use ed_param::bank::ParamDoc;
use parking_lot::Mutex;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Result};
use sb_settings::{ProjectileEditorSettings, Settings};

use super::definition::{spell_bullets, BulletDefinition, SpellSlot};
use super::editor::EDITOR;
use super::params::{is_bullet_param, is_spell_param, ProjectileParams};
use super::result::SimulationResult;
use super::row::ParamRow;
use super::settings::SimulationSettings;

/// The simulation of the selected row: a bullet row, or a spell row and the bullets in its slots. A part of the project.
///
/// It needs only a shared lock. Whoever asks for something gets it for the params and the settings of that moment: the
/// simulation runs again when something that it read has changed since.
#[derive(Debug, Clone, Default)]
pub struct Simulator {
    state: Arc<Mutex<State>>,
}

impl Part for Simulator {}

/// The selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    /// The name of its param.
    pub param: String,
    /// The row's id in the project.
    pub row: u32,
    /// Its ID in the game.
    pub id: i32,
}

/// What the editor shows at a moment.
#[derive(Debug, Clone, Default)]
pub struct Playback {
    pub selected: Option<Selected>,
    /// The bullets of the selected spell that are turned off, by ID.
    pub disabled: HashSet<i32>,
    /// The flight of every bullet the row fires, or `None` when it can't be simulated.
    pub result: Option<Arc<SimulationResult>>,
    /// Goes up every time that `result` changes, for what is built from it.
    pub simulation: u32,
    pub playing: bool,
    /// In seconds, from the start of the simulation.
    pub time: f32,
}

/// Everything that a simulation follows from.
#[derive(Debug, Clone, PartialEq)]
struct Inputs {
    row: u32,
    disabled: HashSet<i32>,
    settings: SimulationSettings,
    prefers_enemies: bool,
    /// The params that were read, with how often each was changed.
    docs: Vec<(DocId, u64)>,
}

#[derive(Debug, Default)]
struct State {
    capture: Option<Arc<()>>,
    shown: Playback,
    /// Additional selection is independent of the row being simulated. The
    /// active row remains the anchor even after toggling it off with Ctrl.
    rows: HashSet<u32>,
    /// Of `shown.result`.
    inputs: Option<Inputs>,
}

impl State {
    /// `ProjectileSimulator.Clear`
    fn clear(&mut self) {
        let simulation = self.shown.simulation.wrapping_add(1);
        *self = Self { shown: Playback { simulation, ..Playback::default() }, ..Self::default() };
    }

    /// Follows the selected row. If its param no longer has it, the row with its ID takes its place, as the params were read
    /// again, and without one nothing is shown any more, as it was deleted.
    fn keep_row<'a>(&mut self, params: &ProjectileParams<'a>) -> Option<(&'a ParamDoc, u32, ParamRow<'a>)> {
        let selected = self.shown.selected.as_mut()?;
        let found = params.get(&selected.param).and_then(|doc| {
            let index = doc.index(selected.row).or_else(|| doc.rows_with_id(selected.id).next())?;
            Some((doc, index, ParamRow::new(doc.param(), index)?))
        });
        let Some((doc, index, row)) = found else {
            self.clear();
            return None;
        };
        let uid = doc.row_uid(index);
        if uid != selected.row {
            self.rows.clear();
            self.rows.insert(uid);
        }
        (selected.row, selected.id) = (uid, row.id());
        Some((doc, selected.row, row))
    }

    /// Brings everything up to date with the project.
    fn refresh(&mut self, project: &Project) -> Result<()> {
        if self.shown.selected.is_none() {
            return Ok(());
        }
        // While the params are read again there are none, and the selection waits for them
        let params = ProjectileParams::of(project)?;
        let Some((doc, uid, row)) = self.keep_row(&params) else { return Ok(()) };

        let settings = project.shared.get::<Settings>();
        let settings = &settings.projectile_editor;
        let bullets = if is_spell_param(doc) { params.bullets_of_spells() } else { Some(doc) };
        let docs = [doc].into_iter().chain(bullets).chain(params.attacks());
        let inputs = Inputs {
            row: uid,
            disabled: self.shown.disabled.clone(),
            settings: SimulationSettings::of(settings),
            prefers_enemies: settings.ProjectileEditor_UseEnemyAttacks,
            docs: docs.map(|doc| (doc.id, doc.changes())).collect(),
        };
        if self.inputs.as_ref() == Some(&inputs) {
            return Ok(());
        }

        let roots = roots(doc, row, &self.shown.disabled);
        let bullets = bullets.filter(|_| !roots.is_empty());
        self.shown.result = bullets.map(|bullets| Arc::new(params.simulate(bullets, &roots, &inputs.settings)));
        self.shown.simulation = self.shown.simulation.wrapping_add(1);
        match &self.shown.result {
            Some(result) => self.shown.time = self.shown.time.min(result.duration),
            None => self.shown.playing = false,
        }
        self.inputs = Some(inputs);
        Ok(())
    }
}

/// The bullets that a row fires. None when it can't be simulated.
fn roots(doc: &ParamDoc, row: ParamRow, disabled: &HashSet<i32>) -> Vec<i32> {
    if is_spell_param(doc) {
        spell_bullets(row).into_iter().map(|bullet| bullet.id).filter(|id| !disabled.contains(id)).collect()
    } else if BulletDefinition::is_readable(row) {
        vec![row.id()]
    } else {
        Vec::new()
    }
}

/// Starts on the normal cast of a spell. Charged and unused slots are there to be turned on, but a spell made up of nothing
/// else starts with all of them so that it doesn't look empty.
fn disabled_at_first(doc: &ParamDoc, row: ParamRow) -> HashSet<i32> {
    if !is_spell_param(doc) {
        return HashSet::new();
    }
    let (normal, others): (Vec<_>, Vec<_>) =
        spell_bullets(row).into_iter().partition(|bullet| bullet.slot == SpellSlot::DEFAULT);
    if normal.is_empty() {
        HashSet::new()
    } else {
        others.into_iter().map(|bullet| bullet.id).collect()
    }
}

fn announce(project: &Project, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: 0, change }));
}

impl Simulator {
    /// What is shown now. Fails while the params aren't loaded.
    pub fn shown(&self, project: &Project) -> Result<Playback> {
        let mut state = self.state.lock();
        state.refresh(project)?;
        Ok(state.shown.clone())
    }

    /// Reconnects the anchor on param reload without running a simulation just to draw the row list.
    pub(crate) fn rows(&self, project: &Project, doc: &ParamDoc) -> Result<(Option<u32>, HashSet<u32>)> {
        let mut state = self.state.lock();
        let active = state
            .keep_row(&ProjectileParams::of(project)?)
            .and_then(|(other, uid, _)| (other.id == doc.id).then_some(uid));
        let rows = state.rows.iter().copied().filter(|uid| doc.index(*uid).is_some()).collect();
        Ok((active, rows))
    }

    pub(crate) fn set_rows(&self, project: &Project, rows: HashSet<u32>) {
        let mut state = self.state.lock();
        if state.rows != rows {
            state.rows = rows;
            drop(state);
            announce(project, ViewChange::Selection);
        }
    }

    /// Shows another row, by its id in the project, starting its playback from the beginning.
    pub fn select(&self, project: &Project, row: u32) -> Result<()> {
        let params = ProjectileParams::of(project)?;
        let doc = params.shown().into_iter().find_map(|doc| Some((doc, doc.index(row)?)));
        let found = doc.and_then(|(doc, index)| Some((doc, ParamRow::new(doc.param(), index)?)));
        let Some((doc, fields)) = found else {
            return Err(AppError::not_found("The row isn't one of a bullet or a spell, or isn't there any more"));
        };

        let settings = project.shared.get::<Settings>();
        let mut state = self.state.lock();
        if state.shown.selected.as_ref().is_some_and(|selected| selected.row == row) {
            drop(state);
            self.set_rows(project, HashSet::from([row]));
            return Ok(());
        }
        state.clear();
        state.rows.insert(row);
        state.shown.disabled = disabled_at_first(doc, fields);
        // The simulation runs when something asks for it, and not here, where nothing else can use the project
        let can_play = !roots(doc, fields, &state.shown.disabled).is_empty()
            && (is_bullet_param(doc) || params.bullets_of_spells().is_some());
        state.shown.playing = can_play && settings.projectile_editor.ProjectileEditor_Auto_Play_On_Select;
        state.shown.selected = Some(Selected { param: doc.name.clone(), row, id: fields.id() });
        drop(state);
        announce(project, ViewChange::Active);
        Ok(())
    }

    /// Shows nothing.
    pub fn clear(&self, project: &Project) {
        self.state.lock().clear();
        announce(project, ViewChange::Active);
    }

    /// Changes what is shown now.
    fn change(&self, project: &Project, change: impl FnOnce(&mut Playback)) -> Result<()> {
        let mut state = self.state.lock();
        state.refresh(project)?;
        state.capture = None;
        change(&mut state.shown);
        drop(state);
        announce(project, ViewChange::Active);
        Ok(())
    }

    /// Turns a bullet of the selected spell on, which plays it from the beginning, or off. `row` is the spell, by its id in
    /// the project. Fails when that isn't what is selected, or the bullet isn't in one of its slots.
    pub fn enable(&self, project: &Project, row: u32, bullet: i32, enabled: bool) -> Result<()> {
        let mut state = self.state.lock();
        state.refresh(project)?;
        let params = ProjectileParams::of(project)?;
        let spell = state.keep_row(&params).filter(|(doc, uid, _)| is_spell_param(doc) && *uid == row);
        if !spell.is_some_and(|(.., fields)| spell_bullets(fields).iter().any(|slot| slot.id == bullet)) {
            return Err(AppError::not_found("The bullet isn't one of the selected spell"));
        }
        state.capture = None;
        let shown = &mut state.shown;
        if enabled {
            shown.disabled.remove(&bullet);
            (shown.playing, shown.time) = (true, 0.0);
        } else {
            shown.disabled.insert(bullet);
        }
        drop(state);
        announce(project, ViewChange::Active);
        Ok(())
    }

    /// Plays, or pauses. A finished simulation starts over.
    pub fn toggle_play(&self, project: &Project) -> Result<()> {
        self.change(project, |shown| {
            let Some(result) = &shown.result else { return };
            if !shown.playing && shown.time >= result.duration {
                shown.time = 0.0;
            }
            shown.playing = !shown.playing;
        })
    }

    /// Pauses, as when the editor is hidden. Unlike [`toggle_play`](Self::toggle_play) it never starts anything.
    pub fn pause(&self, project: &Project) -> Result<()> {
        let mut state = self.state.lock();
        state.capture = None;
        if std::mem::take(&mut state.shown.playing) {
            drop(state);
            announce(project, ViewChange::Active);
        }
        Ok(())
    }

    /// Goes back to the start.
    pub fn stop(&self, project: &Project) -> Result<()> {
        self.change(project, |shown| (shown.playing, shown.time) = (false, 0.0))
    }

    /// Goes to a time and pauses there.
    pub fn seek(&self, project: &Project, time: f32) -> Result<()> {
        self.change(project, |shown| {
            let end = shown.result.as_ref().map_or(0.0, |result| result.duration);
            (shown.playing, shown.time) = (false, time.max(0.0).min(end));
        })
    }

    /// Lets time pass, in seconds, and gives what is shown then. For the viewport, with every frame.
    pub fn advance(&self, project: &Project, seconds: f32) -> Result<Playback> {
        let settings = project.shared.get::<Settings>();
        let settings = &settings.projectile_editor;
        let mut state = self.state.lock();
        state.refresh(project)?;
        let (shown, finished) = advance(&mut state.shown, settings, seconds);
        drop(state);
        if finished {
            announce(project, ViewChange::Active);
        }
        Ok(shown)
    }

    /// Advance only the simulation for which the viewport has finished
    /// loading its effects. Never rebuild a simulation on the draw thread.
    pub(crate) fn frame(
        &self,
        simulation: u32,
        settings: &ProjectileEditorSettings,
        seconds: f32,
    ) -> Option<(Playback, bool)> {
        let mut state = self.state.lock();
        (state.shown.simulation == simulation).then(|| advance(&mut state.shown, settings, seconds))
    }
}

fn advance(shown: &mut Playback, settings: &ProjectileEditorSettings, seconds: f32) -> (Playback, bool) {
    let Some(result) = shown.result.as_ref().filter(|_| shown.playing) else { return (shown.clone(), false) };
    shown.time += seconds * settings.ProjectileEditor_Speed;
    if shown.time >= result.duration {
        shown.playing = settings.ProjectileEditor_Loop;
        shown.time = if shown.playing { 0.0 } else { result.duration };
    }
    (shown.clone(), !shown.playing)
}
