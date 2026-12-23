use super::index::{roots, states_of};
use super::part::Fxr1Part;
use crate::fx_model::older::Forms;
use indexmap::IndexMap;
use sb_fx::fxr1::{Fxr1, ObjectId, State};
use sb_io::{Error, Result, SoulsFile};

/// What a new action or exit starts as: the one that is the most common in the effects of a game.
///
/// If two are equally common, the first one that was met is taken.
#[derive(Debug, Clone, Default)]
pub struct Fxr1Templates {
    /// The version and width of the files.
    kind: Option<(i32, bool)>,
    actions: IndexMap<i32, Forms<Alone, ()>>,
    exits: Forms<Alone, ()>,
}

/// An action or exit in a file of its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Alone {
    file: Vec<u8>,
    /// How many nodes of each container are packed. In so small a file others are taken to be packed when it is read.
    packed: Vec<i32>,
}

impl Alone {
    fn new(file: &Fxr1, object: ObjectId) -> Result<Self> {
        let part = Fxr1Part::new(file, object);
        let part = part.ok_or_else(|| Error::invalid_data("The effect refers to something that isn't there"))?;
        let packed = part.packed_counts();
        Ok(Self { file: part.into_file().to_bytes()?, packed })
    }

    fn read(&self, object: impl Fn(&State) -> Option<ObjectId>) -> Option<Fxr1Part> {
        let file = Fxr1::from_bytes(&self.file).ok()?;
        let mut part = Fxr1Part::new(&file, object(states(&file).first()?)?)?;
        part.set_packed_counts(&self.packed);
        Some(part)
    }
}

impl Fxr1Templates {
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts the actions and exits of the states of a file. All files must be of one game.
    pub fn add(&mut self, file: &Fxr1) -> Result<()> {
        let kind = (file.version, file.wide);
        if *self.kind.get_or_insert(kind) != kind {
            return Err(Error::invalid_operation("The effect is of another game than the templates"));
        }
        for state in states(file) {
            for &id in &state.actions {
                let form = Alone::new(file, ObjectId::Action(id))?;
                if let Some(action) = file.actions.get(id) {
                    self.actions.entry(action.action_type).or_default().add(form, ());
                }
            }
            for &id in &state.transitions {
                self.exits.add(Alone::new(file, ObjectId::Transition(id))?, ());
            }
        }
        Ok(())
    }

    /// The types of actions that can be made, each with how many of it there are.
    pub fn actions(&self) -> IndexMap<i32, usize> {
        self.actions.iter().map(|(&id, forms)| (id, forms.count())).collect()
    }

    pub fn new_action(&self, action_type: i32) -> Option<Fxr1Part> {
        let (form, ..) = self.actions.get(&action_type)?.most_common()?;
        form.read(|state| state.actions.first().copied().map(ObjectId::Action))
    }

    /// An exit that ends the effect.
    pub fn new_exit(&self) -> Option<Fxr1Part> {
        let (form, ..) = self.exits.most_common()?;
        form.read(|state| state.transitions.first().copied().map(ObjectId::Transition))
    }

    /// How many exits have the condition of a new one.
    pub fn exit_count(&self) -> usize {
        self.exits.most_common().map_or(0, |(.., count)| count)
    }
}

/// The states of every root of a file.
fn states(file: &Fxr1) -> Vec<&State> {
    let ids = roots(file).into_iter().filter_map(|root| states_of(file, root)).flatten();
    ids.filter_map(|&id| file.states.get(id)).collect()
}
