use super::ids::{Call, ListKind};
use super::walk;
use indexmap::IndexMap;
use sb_fx::ffxdlse::{Action, FfxDlse, FxEffect as Effect, ParamList, State, StreamFormat, Trigger};
use sb_io::{Error, Result, SoulsFile};

/// What a new action or exit starts as: the one that is the most common in the effects of a game.
///
/// Those that are the same in a file are counted together. If two are equally common, the first one that was met is
/// taken.
#[derive(Debug, Clone)]
pub struct DlseTemplates {
    format: StreamFormat,
    actions: IndexMap<i32, Forms<Action>>,
    exits: Forms<Trigger>,
}

/// The different ones of a kind by their bytes, each with how many there are.
#[derive(Debug, Clone)]
struct Forms<T>(IndexMap<Vec<u8>, (usize, T)>);

impl<T> Forms<T> {
    fn new() -> Self {
        Self(IndexMap::new())
    }

    fn add(&mut self, bytes: Vec<u8>, item: T) {
        self.0.entry(bytes).or_insert((0, item)).0 += 1;
    }

    fn most_common(&self) -> Option<&(usize, T)> {
        self.0.values().reduce(|best, form| if form.0 > best.0 { form } else { best })
    }

    fn count(&self) -> usize {
        self.0.values().map(|(count, _)| count).sum()
    }
}

impl DlseTemplates {
    pub fn new(format: StreamFormat) -> Self {
        Self { format, actions: IndexMap::new(), exits: Forms::new() }
    }

    /// Counts the actions and exits of a file. The actions are those of the states and those called by them, also
    /// through calls of effects.
    pub fn add(&mut self, file: &FfxDlse) -> Result<()> {
        if file.format != self.format {
            return Err(Error::invalid_operation("The effect is of another game than the templates"));
        }
        for whole in walk::effects(&file.effect) {
            for state in &whole.effect.state_map.states {
                for action in &state.actions {
                    self.add_action(action.clone())?;
                }
                for exit in &state.triggers {
                    // Where it leads doesn't matter
                    let exit = Trigger { state_index: -1, ..exit.clone() };
                    let bytes = self.bytes(State { triggers: vec![exit.clone()], ..State::default() })?;
                    self.exits.add(bytes, exit);
                }
            }
        }
        Ok(())
    }

    fn add_action(&mut self, action: Action) -> Result<()> {
        let bytes = self.bytes(State { actions: vec![action.clone()], ..State::default() })?;
        let list = action.param_list.clone();
        self.actions.entry(action.id).or_insert_with(Forms::new).add(bytes, action);
        self.add_called(&list)
    }

    fn add_called(&mut self, list: &ParamList) -> Result<()> {
        for param in &list.params {
            // As in C#, without those that are wrapped
            match Call::of_param(param) {
                Some(Call { kind: ListKind::Action(id), list }) => {
                    self.add_action(Action { class_version: None, id, param_list: list.clone() })?;
                }
                Some(Call { list, .. }) => self.add_called(list)?,
                None => {}
            }
        }
        Ok(())
    }

    /// A state alone in a file.
    fn bytes(&self, state: State) -> Result<Vec<u8>> {
        let mut effect = Effect::default();
        effect.state_map.states.push(state);
        FfxDlse { format: self.format, effect }.to_bytes()
    }

    /// The actions that can be made, each with how many of it there are.
    pub fn actions(&self) -> IndexMap<i32, usize> {
        self.actions.iter().map(|(&id, forms)| (id, forms.count())).collect()
    }

    pub fn new_action(&self, id: i32) -> Option<Action> {
        Some(self.actions.get(&id)?.most_common()?.1.clone())
    }

    /// An exit that ends the effect.
    pub fn new_exit(&self) -> Option<Trigger> {
        Some(self.exits.most_common()?.1.clone())
    }

    /// How many exits have the condition of a new one.
    pub fn exit_count(&self) -> usize {
        self.exits.most_common().map_or(0, |form| form.0)
    }
}
