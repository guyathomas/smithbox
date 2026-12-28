//! An ESD as the editor works on it, whichever game it is from.
//!
//! [`sb_scripts::Esd`] holds commands and states by value and conditions by their place. Here each has an id for as long as
//! the file is open, because comments, search hits, checks and undo mean a certain block, also after others were added
//! or it was moved. What was taken out stays in memory, so an undo brings back the very same object.

use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::DcxType;
use sb_edit::IdMap;
use sb_fx::esd::{CommandList as DlseList, CommandPlace, DlseSource};
use sb_fx::esddlse::{EventId, TransitionId};
use sb_fx::EsdDlse;
use sb_io::Result;
use sb_scripts::esd::{self as format, Esd};

/// What an ESD scripts. It gives the catalogue, and the group in the file list; the order is that of the groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize, ts_rs::TS)]
pub enum ScriptKind {
    Talk,
    Chr,
    Menu,
    Event,
    AI,
    Other,
}

impl ScriptKind {
    /// As in the catalogue.
    pub fn name(self) -> &'static str {
        match self {
            Self::Talk => "Talk",
            Self::Chr => "Chr",
            Self::Menu => "Menu",
            Self::Event => "Event",
            Self::AI => "AI",
            Self::Other => "Other",
        }
    }
}

/// An id of an object in an [`EsdModel`]. Only the model gives them out, so its objects can be had without a check.
pub trait ObjectId: Copy {
    /// The id for the page: one of the project's.
    fn uid(self) -> u32;
    #[doc(hidden)]
    fn from_uid(uid: u32) -> Self;
}

macro_rules! ids {
    ($($(#[$note:meta])* $id:ident)*) => {
        $(
            $(#[$note])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, ts_rs::TS)]
            pub struct $id(u32);

            impl ObjectId for $id {
                fn uid(self) -> u32 {
                    self.0
                }

                fn from_uid(uid: u32) -> Self {
                    Self(uid)
                }
            }
        )*
    };
}

ids! { StateId ConditionId CommandId }

/// A block of a machine, which a comment or a search hit can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Block {
    State(StateId),
    Condition(ConditionId),
    Command(CommandId),
}

impl Block {
    pub fn uid(self) -> u32 {
        match self {
            Self::State(id) => id.0,
            Self::Condition(id) => id.0,
            Self::Command(id) => id.0,
        }
    }
}

/// The states of a machine by their ID in the game, in the order they are written.
pub type Machine = IndexMap<i64, StateId>;

/// The machines by their ID in the game, in the order they are written.
pub type Machines = IndexMap<i64, Arc<Machine>>;

/// One step of a machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub entry: Vec<CommandId>,
    /// Run while the machine waits in the state.
    pub during: Vec<CommandId>,
    pub exit: Vec<CommandId>,
    pub conditions: Vec<ConditionId>,
}

/// A transition. Several states and conditions can have the same one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Condition {
    /// The ID of a state in the machine.
    pub target: Option<i64>,
    /// Run when it is taken.
    pub pass: Vec<CommandId>,
    pub subconditions: Vec<ConditionId>,
    /// The bytecode of the test.
    pub evaluator: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub bank: i32,
    pub id: i32,
    /// The bytecode of each argument.
    pub args: Vec<Vec<u8>>,
}

/// One of the lists of a state or condition that hold commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS)]
pub enum CommandList {
    Entry,
    During,
    Exit,
    Pass,
}

/// What a command is. Banks 5, 6 and 7 belong to the language and not to the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandKind {
    /// Bank 1: a command of the game.
    Game,
    /// Bank 6: runs another machine of the file, by its ID.
    CallMachine,
    /// Bank 7, ID -1: ends the machine with a result.
    Return,
    Other,
}

impl State {
    /// In the order they are shown.
    pub fn lists(&self) -> [(CommandList, &Vec<CommandId>); 3] {
        [(CommandList::Entry, &self.entry), (CommandList::During, &self.during), (CommandList::Exit, &self.exit)]
    }

    /// All of its own commands, those on entry first, without those of its conditions.
    pub fn commands(&self) -> impl Iterator<Item = CommandId> + '_ {
        self.entry.iter().chain(&self.during).chain(&self.exit).copied()
    }

    /// `None` for [`CommandList::Pass`], which a condition has.
    pub fn list_mut(&mut self, list: CommandList) -> Option<&mut Vec<CommandId>> {
        match list {
            CommandList::Entry => Some(&mut self.entry),
            CommandList::During => Some(&mut self.during),
            CommandList::Exit => Some(&mut self.exit),
            CommandList::Pass => None,
        }
    }
}

impl Command {
    pub fn new(bank: i32, id: i32, args: Vec<Vec<u8>>) -> Self {
        Self { bank, id, args }
    }

    pub fn kind(&self) -> CommandKind {
        match (self.bank, self.id) {
            (1, _) => CommandKind::Game,
            (6, _) => CommandKind::CallMachine,
            (7, -1) => CommandKind::Return,
            _ => CommandKind::Other,
        }
    }

    /// The ID of the machine it runs.
    pub fn callee(&self) -> Option<i64> {
        (self.kind() == CommandKind::CallMachine).then_some(self.id.into())
    }
}

/// The objects of one type, by id. None is ever removed.
#[derive(Debug, Clone)]
pub struct Arena<I, T> {
    ids: IdMap,
    items: Vec<T>,
    of: PhantomData<fn() -> I>,
}

impl<I, T> Default for Arena<I, T> {
    fn default() -> Self {
        Self { ids: IdMap::default(), items: Vec::new(), of: PhantomData }
    }
}

impl<I: ObjectId, T> Arena<I, T> {
    /// `uid` must be newer than those before it.
    pub(super) fn add(&mut self, uid: u32, item: T) -> I {
        self.ids.add(uid..uid + 1);
        self.items.push(item);
        I::from_uid(uid)
    }

    fn find(&self, uid: u32) -> Option<I> {
        self.ids.index(uid).map(|_| I::from_uid(uid))
    }

    fn place(&self, id: I) -> usize {
        self.ids.index(id.uid()).expect("an id is only used in its own file") as usize
    }

    fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        self.items.iter().enumerate().filter_map(|(place, item)| Some((I::from_uid(self.ids.id(place as u32)?), item)))
    }
}

impl<I: ObjectId, T> Index<I> for Arena<I, T> {
    type Output = T;

    /// # Panics
    /// With an id of another file.
    fn index(&self, id: I) -> &T {
        &self.items[self.place(id)]
    }
}

impl<I: ObjectId, T> IndexMut<I> for Arena<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        let place = self.place(id);
        &mut self.items[place]
    }
}

/// What an ESD has beside its machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub long_format: bool,
    pub dark_souls_count: i32,
    pub name: Option<String>,
    pub unk70: i32,
    pub unk74: i32,
    pub unk78: i32,
    pub unk7c: i32,
    /// Not content: how the end of the file is padded.
    pub end_alignment: i32,
    pub padding: Vec<u8>,
}

/// Demon's Souls: the file that an ESD was read from, and what came from which of its objects.
#[derive(Debug, Clone)]
pub struct DlseOrigin {
    pub original: Arc<EsdDlse>,
    /// Of the file itself. A loose one is saved with it.
    pub compression: DcxType,
    conditions: IndexMap<ConditionId, TransitionId>,
    commands: HashMap<CommandId, EventId>,
}

/// Gives the ids of new objects: `project.new_id()`, or numbers that count up where there is no project.
pub type NewId<'a> = dyn FnMut() -> u32 + 'a;

/// One ESD. Clones share nothing, so files hold it in an `Arc`. [`Editing`](super::Editing) changes it.
#[derive(Debug, Clone)]
pub struct EsdModel {
    pub header: Header,
    pub(super) machines: Machines,
    pub(super) states: Arena<StateId, State>,
    pub(super) conditions: Arena<ConditionId, Condition>,
    pub(super) commands: Arena<CommandId, Command>,
    /// How it was compressed in its place, which is how it is saved. Always `None` for Demon's Souls, as in C#.
    pub compression: DcxType,
    /// `None` for other games, and for a new ESD of Demon's Souls.
    pub dlse: Option<DlseOrigin>,
}

impl Default for EsdModel {
    fn default() -> Self {
        Self::from_esd(&Esd::default(), DcxType::None, &mut || 0)
    }
}

impl Index<StateId> for EsdModel {
    type Output = State;

    fn index(&self, id: StateId) -> &State {
        &self.states[id]
    }
}

impl Index<ConditionId> for EsdModel {
    type Output = Condition;

    fn index(&self, id: ConditionId) -> &Condition {
        &self.conditions[id]
    }
}

impl Index<CommandId> for EsdModel {
    type Output = Command;

    fn index(&self, id: CommandId) -> &Command {
        &self.commands[id]
    }
}

/// How many ids [`EsdModel::from_esd`] takes, so that they can be taken in one block.
pub fn count_objects(esd: &Esd) -> u32 {
    let states = esd.state_groups.values().flat_map(IndexMap::values);
    let of_state =
        |state: &format::State| 1 + state.entry_commands.len() + state.exit_commands.len() + state.while_commands.len();
    let conditions = esd.conditions.iter().map(|condition| 1 + condition.pass_commands.len());
    (states.map(of_state).sum::<usize>() + conditions.sum::<usize>()) as u32
}

impl EsdModel {
    pub fn from_esd(esd: &Esd, compression: DcxType, new_id: &mut NewId) -> Self {
        Self::build(esd, compression, new_id, |_, _| {})
    }

    /// Fails for what [`sb_fx::esd::to_esd`] does.
    pub fn from_dlse(esd: &Esd, source: DlseSource, compression: DcxType, new_id: &mut NewId) -> Self {
        let DlseSource { original, conditions, commands } = source;
        let mut placed = HashMap::new();
        let mut model = Self::build(esd, DcxType::None, new_id, |place, id| {
            if let Some(event) = commands.get(&place) {
                placed.insert(id, *event);
            }
        });
        let id = |place: format::ConditionId| Some(ConditionId(model.conditions.ids.id(place.0 as u32)?));
        let conditions =
            conditions.into_iter().filter_map(|(place, transition)| Some((id(place)?, transition))).collect();
        model.dlse = Some(DlseOrigin { original: Arc::new(original), compression, conditions, commands: placed });
        model
    }

    /// `placed` gets the commands that Demon's Souls can have.
    fn build(
        esd: &Esd,
        compression: DcxType,
        new_id: &mut NewId,
        mut placed: impl FnMut(CommandPlace, CommandId),
    ) -> Self {
        let mut model = Self {
            header: Header {
                long_format: esd.long_format,
                dark_souls_count: esd.dark_souls_count,
                name: esd.name.clone(),
                unk70: esd.unk70,
                unk74: esd.unk74,
                unk78: esd.unk78,
                unk7c: esd.unk7c,
                end_alignment: esd.end_alignment,
                padding: esd.padding.clone(),
            },
            machines: Machines::new(),
            states: Arena::default(),
            conditions: Arena::default(),
            commands: Arena::default(),
            compression,
            dlse: None,
        };
        type Place<'a> = &'a dyn Fn(usize) -> Option<CommandPlace>;
        let mut add = |model: &mut Self, new_id: &mut NewId, list: &[format::CommandCall], place: Place| {
            let mut ids = Vec::with_capacity(list.len());
            for (index, call) in list.iter().enumerate() {
                let command = Command::new(call.command_bank, call.command_id, call.arguments.clone());
                let id = model.commands.add(new_id(), command);
                if let Some(place) = place(index) {
                    placed(place, id);
                }
                ids.push(id);
            }
            ids
        };
        // Those that a condition leads to can come later, so their ids are added afterwards
        for (index, from) in esd.conditions.iter().enumerate() {
            let condition = format::ConditionId(index);
            let pass =
                add(&mut model, new_id, &from.pass_commands, &|index| Some(CommandPlace::Pass { condition, index }));
            let condition = Condition {
                target: from.target_state,
                pass,
                subconditions: Vec::new(),
                evaluator: from.evaluator.clone(),
            };
            model.conditions.add(new_id(), condition);
        }
        for (index, from) in esd.conditions.iter().enumerate() {
            model.conditions.items[index].subconditions = model.condition_ids(&from.subconditions);
        }
        for (&group, states) in &esd.state_groups {
            let mut machine = Machine::with_capacity(states.len());
            for (&state, from) in states {
                let place = |list| move |index| Some(CommandPlace::State { group, state, list, index });
                let entry = add(&mut model, new_id, &from.entry_commands, &place(DlseList::Entry));
                let during = add(&mut model, new_id, &from.while_commands, &|_| None);
                let exit = add(&mut model, new_id, &from.exit_commands, &place(DlseList::Exit));
                let conditions = model.condition_ids(&from.conditions);
                let id = model.states.add(new_id(), State { entry, during, exit, conditions });
                machine.insert(state, id);
            }
            model.machines.insert(group, Arc::new(machine));
        }
        model
    }

    /// A place that isn't there is left out; the reader of the format doesn't make any.
    fn condition_ids(&self, places: &[format::ConditionId]) -> Vec<ConditionId> {
        places.iter().filter_map(|place| Some(ConditionId(self.conditions.ids.id(place.0 as u32)?))).collect()
    }

    /// As it is written. Every condition is in it, also those that nothing leads to; the writer leaves them out.
    pub fn to_esd(&self) -> Esd {
        self.unbuild(|_, _| {})
    }

    /// With what [`sb_fx::esd::from_esd`] needs to write it for Demon's Souls.
    pub fn to_dlse_parts(&self) -> (Esd, Option<DlseSource>) {
        let Some(origin) = &self.dlse else { return (self.to_esd(), None) };
        let mut commands = HashMap::new();
        let esd = self.unbuild(|id, place| {
            if let Some(event) = origin.commands.get(&id) {
                commands.insert(place, *event);
            }
        });
        let place = |id: ConditionId| format::ConditionId(self.conditions.place(id));
        let conditions = origin.conditions.iter().map(|(id, transition)| (place(*id), *transition)).collect();
        (esd, Some(DlseSource { original: EsdDlse::clone(&origin.original), conditions, commands }))
    }

    /// The file of Demon's Souls. Fails for what it can't hold.
    pub fn to_dlse(&self) -> Result<EsdDlse> {
        let (esd, source) = self.to_dlse_parts();
        sb_fx::esd::from_esd(&esd, source.as_ref())
    }

    fn unbuild(&self, mut placed: impl FnMut(CommandId, CommandPlace)) -> Esd {
        let Header { long_format, dark_souls_count, name, unk70, unk74, unk78, unk7c, end_alignment, padding } =
            self.header.clone();
        let mut calls = |list: &[CommandId], place: &dyn Fn(usize) -> Option<CommandPlace>| {
            let call = |(index, &id): (usize, &CommandId)| {
                if let Some(place) = place(index) {
                    placed(id, place);
                }
                let command = &self[id];
                format::CommandCall::new(command.bank, command.id, command.args.clone())
            };
            list.iter().enumerate().map(call).collect::<Vec<_>>()
        };
        let places = |ids: &[ConditionId]| {
            ids.iter().map(|id| format::ConditionId(self.conditions.place(*id))).collect::<Vec<_>>()
        };
        let mut esd =
            Esd { name, unk70, unk74, unk78, unk7c, end_alignment, padding, ..Esd::new(long_format, dark_souls_count) };
        for (index, from) in self.conditions.items.iter().enumerate() {
            let condition = format::ConditionId(index);
            esd.conditions.push(format::Condition {
                target_state: from.target,
                pass_commands: calls(&from.pass, &|index| Some(CommandPlace::Pass { condition, index })),
                subconditions: places(&from.subconditions),
                evaluator: from.evaluator.clone(),
            });
        }
        for (&group, machine) in &self.machines {
            let mut states = IndexMap::with_capacity(machine.len());
            for (&state, &id) in machine.iter() {
                let from = &self[id];
                let place = |list| move |index| Some(CommandPlace::State { group, state, list, index });
                let to = format::State {
                    conditions: places(&from.conditions),
                    entry_commands: calls(&from.entry, &place(DlseList::Entry)),
                    exit_commands: calls(&from.exit, &place(DlseList::Exit)),
                    while_commands: calls(&from.during, &|_| None),
                };
                states.insert(state, to);
            }
            esd.state_groups.insert(group, states);
        }
        esd
    }

    pub fn machines(&self) -> &Machines {
        &self.machines
    }

    pub fn machine(&self, id: i64) -> Option<&Machine> {
        self.machines.get(&id).map(|machine| &**machine)
    }

    /// The object with this id, also one that was taken out.
    pub fn find(&self, uid: u32) -> Option<Block> {
        let state = self.states.find(uid).map(Block::State);
        let condition = || self.conditions.find(uid).map(Block::Condition);
        state.or_else(condition).or_else(|| self.commands.find(uid).map(Block::Command))
    }

    pub fn find_state(&self, uid: u32) -> Option<StateId> {
        self.states.find(uid)
    }

    pub fn find_condition(&self, uid: u32) -> Option<ConditionId> {
        self.conditions.find(uid)
    }

    pub fn find_command(&self, uid: u32) -> Option<CommandId> {
        self.commands.find(uid)
    }

    /// Everything that was ever in the file, in no order that means something.
    pub fn all_conditions(&self) -> impl Iterator<Item = (ConditionId, &Condition)> {
        self.conditions.iter()
    }

    /// The conditions that these lead to, each once, and themselves: the last one first, and before the others what it
    /// leads to, from its last subcondition on. Lists that a user sees have this order in C#.
    pub fn reachable(&self, from: impl IntoIterator<Item = ConditionId>) -> Vec<ConditionId> {
        self.reachable_besides(from, &mut HashSet::new())
    }

    /// As [`reachable`](Self::reachable), but without those that are in `seen`, which gets the new ones.
    pub fn reachable_besides(
        &self,
        from: impl IntoIterator<Item = ConditionId>,
        seen: &mut HashSet<ConditionId>,
    ) -> Vec<ConditionId> {
        let mut open: Vec<_> = from.into_iter().collect();
        let mut found = Vec::new();
        while let Some(id) = open.pop() {
            if seen.insert(id) {
                found.push(id);
                open.extend(&self[id].subconditions);
            }
        }
        found
    }

    /// The conditions of all states of a machine, in the order of [`reachable`](Self::reachable).
    pub fn conditions_of(&self, machine: &Machine) -> Vec<ConditionId> {
        self.reachable(machine.values().flat_map(|state| self[*state].conditions.iter().copied()))
    }
}

impl EsdModel {
    /// IDs for a scratch copy, above even the objects that are only in the undo history.
    pub(crate) fn local_ids(&self) -> impl FnMut() -> u32 {
        let mut next = self
            .states
            .iter()
            .map(|(id, _)| id.uid())
            .chain(self.conditions.iter().map(|(id, _)| id.uid()))
            .chain(self.commands.iter().map(|(id, _)| id.uid()))
            .max()
            .unwrap_or_default();
        move || {
            next += 1;
            next
        }
    }
}
