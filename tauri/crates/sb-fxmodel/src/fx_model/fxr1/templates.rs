use super::index::{roots, states_of};
use super::part::Fxr1Part;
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
    actions: IndexMap<i32, Forms>,
    exits: Forms,
}

/// The different ones of a kind, each with how many there are.
#[derive(Debug, Clone, Default)]
struct Forms(IndexMap<Form, usize>);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Form {
    /// A file with nothing else.
    file: Vec<u8>,
    /// How many nodes of each container are packed. In so small a file others are taken to be packed when it is read.
    packed: Vec<i32>,
}

impl Forms {
    fn add(&mut self, file: &Fxr1, object: ObjectId) -> Result<()> {
        if let Some(part) = Fxr1Part::new(file, object) {
            let packed = part.packed_counts();
            *self.0.entry(Form { file: part.into_file().to_bytes()?, packed }).or_default() += 1;
        }
        Ok(())
    }

    fn most_common(&self) -> Option<(&Form, usize)> {
        let forms = self.0.iter().map(|(form, &count)| (form, count));
        forms.reduce(|best, form| if form.1 > best.1 { form } else { best })
    }

    fn make(&self, object: impl Fn(&State) -> Option<ObjectId>) -> Option<Fxr1Part> {
        let (form, _) = self.most_common()?;
        let file = Fxr1::from_bytes(&form.file).ok()?;
        let state = states(&file).into_iter().next()?;
        let mut part = Fxr1Part::new(&file, object(state)?)?;
        part.set_packed_counts(&form.packed);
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
                if let Some(action) = file.actions.get(id) {
                    self.actions.entry(action.action_type).or_default().add(file, ObjectId::Action(id))?;
                }
            }
            for &id in &state.transitions {
                self.exits.add(file, ObjectId::Transition(id))?;
            }
        }
        Ok(())
    }

    /// The types of actions that can be made, each with how many of it there are.
    pub fn actions(&self) -> IndexMap<i32, usize> {
        self.actions.iter().map(|(&id, forms)| (id, forms.0.values().sum())).collect()
    }

    pub fn new_action(&self, action_type: i32) -> Option<Fxr1Part> {
        self.actions.get(&action_type)?.make(|state| state.actions.first().copied().map(ObjectId::Action))
    }

    /// An exit that ends the effect.
    pub fn new_exit(&self) -> Option<Fxr1Part> {
        self.exits.make(|state| state.transitions.first().copied().map(ObjectId::Transition))
    }

    /// How many exits have the condition of a new one.
    pub fn exit_count(&self) -> usize {
        self.exits.most_common().map_or(0, |(_, count)| count)
    }
}

/// The states of every root of a file.
fn states(file: &Fxr1) -> Vec<&State> {
    let ids = roots(file).into_iter().filter_map(|root| states_of(file, root)).flatten();
    ids.filter_map(|&id| file.states.get(id)).collect()
}
