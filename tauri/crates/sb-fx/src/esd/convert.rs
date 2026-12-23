//! Demon's Souls ESDs as [`Esd`], and back.
//!
//! Machines are state groups, states are states (without a While list), transitions are conditions, and commands are calls
//! of bank 1. A transition with host events is a condition with subconditions: its own target is the first, and the
//! target of each host event the next. The last host event has none and only ends the list.

use crate::esddlse::{
    Event, EventId, ExternalEvent, HostEvent, Map, MapState, StateId, Target, Transition, TransitionId, MAX_EVENT_ARGS,
};
use crate::EsdDlse;
use indexmap::{IndexMap, IndexSet};
use sb_io::{Error, Result};
use sb_scripts::esd::{CommandCall, Condition, ConditionId, Esd, State};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// The file an [`Esd`] was made from, and what came from which of its objects. With it [`from_esd`] writes what an `Esd`
/// can't hold: the order of each machine's transition list, commands that are shared, the header and the tail value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DlseSource {
    pub original: EsdDlse,
    /// The order matters when machines share a transition: the first condition takes its place in the lists of both.
    pub conditions: IndexMap<ConditionId, TransitionId>,
    /// An edit that moves a command has to move its place here too. Otherwise what was shared is written several times.
    pub commands: HashMap<CommandPlace, EventId>,
}

/// Where a command is in an [`Esd`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandPlace {
    State { group: i64, state: i64, list: CommandList, index: usize },
    Pass { condition: ConditionId, index: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandList {
    Entry,
    Exit,
}

/// What Demon's Souls can't hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DlseProblemKind {
    /// The ID of a machine or state is beyond 32 bits (detail: the ID).
    IdTooLarge,
    /// States have no While list.
    WhileCommands,
    /// Commands have no bank, so there are no calls of machines (6), no returns (7) and no bank 5 (detail: the bank).
    CommandBank,
    /// More than [`MAX_EVENT_ARGS`] (detail: the count).
    TooManyArgs,
    SubconditionsWithPassCommands,
    SubconditionsWithTarget,
    /// The target isn't in the machine (detail: its ID).
    TargetOutsideMachine,
}

impl DlseProblemKind {
    /// The localization key of what the user sees.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::IdTooLarge => "ESD_Des_Problem_IdTooLarge",
            Self::WhileCommands => "ESD_Des_Problem_WhileCommands",
            Self::CommandBank => "ESD_Des_Problem_CommandBank",
            Self::TooManyArgs => "ESD_Des_Problem_TooManyArgs",
            Self::SubconditionsWithPassCommands => "ESD_Des_Problem_SubconditionsWithPassCommands",
            Self::SubconditionsWithTarget => "ESD_Des_Problem_SubconditionsWithTarget",
            Self::TargetOutsideMachine => "ESD_Des_Problem_TargetOutsideMachine",
        }
    }
}

/// Something that Demon's Souls can't hold, and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DlseProblem {
    pub kind: DlseProblemKind,
    pub machine: i64,
    pub state: Option<i64>,
    pub detail: i64,
}

impl fmt::Display for DlseProblem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "machine {}", self.machine)?;
        if let Some(state) = self.state {
            write!(f, " state {state}")?;
        }
        let detail = self.detail;
        match self.kind {
            DlseProblemKind::IdTooLarge => write!(f, ": the id {detail} doesn't fit 32 bits"),
            DlseProblemKind::WhileCommands => write!(f, ": DES has no While commands"),
            DlseProblemKind::CommandBank => write!(f, ": a bank {detail} command (DES commands have no bank)"),
            DlseProblemKind::TooManyArgs => {
                write!(f, ": a command with {detail} arguments (DES allows {MAX_EVENT_ARGS})")
            }
            DlseProblemKind::SubconditionsWithPassCommands => {
                write!(f, ": a condition with subconditions can't have pass commands in DES")
            }
            DlseProblemKind::SubconditionsWithTarget => {
                write!(f, ": a condition with subconditions can't have a target state in DES")
            }
            DlseProblemKind::TargetOutsideMachine => {
                write!(f, ": leads to state {detail}, which isn't in the machine")
            }
        }
    }
}

fn unsupported<T>(problem: impl fmt::Display) -> Result<T> {
    Err(Error::unsupported(format!("DES ESD: {problem}")))
}

/// What an ID refers to. Only a file that was changed in a wrong way has others.
fn item<T>(items: &[T], index: usize) -> Result<&T> {
    items.get(index).ok_or_else(|| Error::invalid_operation(format!("DES ESD: there is no object {index}.")))
}

/// Fails for what the original files don't have and an [`Esd`] can't hold, such as a machine that leads into another.
pub fn to_esd(file: &EsdDlse) -> Result<(Esd, DlseSource)> {
    let mut esd = Esd::new(false, 1);
    let mut source = DlseSource { original: file.clone(), ..DlseSource::default() };
    for map in &file.maps {
        let group = i64::from(map.id);
        if esd.state_groups.contains_key(&group) {
            return unsupported(format_args!("machine {group} appears twice."));
        }
        let mut states = IndexMap::new();
        for &id in &map.states {
            let id = item(&file.states, id.0)?.id;
            if states.insert(i64::from(id), State::default()).is_some() {
                return unsupported(format_args!("machine {group} has state {id} twice."));
            }
        }

        let mut machine = Machine {
            file,
            group,
            states: map.states.iter().copied().collect(),
            known: HashMap::new(),
            esd: &mut esd,
            source: &mut source,
        };
        for &id in &map.states {
            let from = item(&file.states, id.0)?;
            let state = i64::from(from.id);
            let place = |list| move |index| CommandPlace::State { group, state, list, index };
            let entry_commands = machine.commands(&from.entry_events, place(CommandList::Entry))?;
            let exit_commands = machine.commands(&from.exit_events, place(CommandList::Exit))?;
            let conditions = from.transitions.iter().map(|&id| machine.condition(id)).collect::<Result<_>>()?;
            states.insert(state, State { conditions, entry_commands, exit_commands, while_commands: Vec::new() });
        }
        // Subconditions that only the machine's list has aren't lost for `from_esd`
        for &id in &map.transitions {
            machine.condition(id)?;
        }
        esd.state_groups.insert(group, states);
    }
    Ok((esd, source))
}

struct Machine<'a> {
    file: &'a EsdDlse,
    group: i64,
    states: HashSet<StateId>,
    known: HashMap<TransitionId, ConditionId>,
    esd: &'a mut Esd,
    source: &'a mut DlseSource,
}

impl Machine<'_> {
    /// One call for each place, also where the file shares the command, so that each can be edited.
    fn commands(&mut self, events: &[EventId], place: impl Fn(usize) -> CommandPlace) -> Result<Vec<CommandCall>> {
        let mut commands = Vec::with_capacity(events.len());
        for (index, &id) in events.iter().enumerate() {
            let Event::External(event) = item(&self.file.events, id.0)? else {
                return unsupported("a host event outside a subcondition list.");
            };
            commands.push(CommandCall::new(1, event.command_id, event.args.clone()));
            self.source.commands.insert(place(index), id);
        }
        Ok(commands)
    }

    /// Without recursion, since a damaged file can nest subconditions as deep as it likes.
    fn condition(&mut self, id: TransitionId) -> Result<ConditionId> {
        let mut open = Vec::new();
        let first = self.enter(id, &mut open)?;
        while let Some((parent, subconditions)) = open.last_mut() {
            let parent = *parent;
            match subconditions.next() {
                Some(id) => {
                    let id = self.enter(id, &mut open)?;
                    self.esd.conditions[parent.0].subconditions.push(id);
                }
                None => drop(open.pop()),
            }
        }
        Ok(first)
    }

    fn enter(
        &mut self,
        id: TransitionId,
        open: &mut Vec<(ConditionId, std::vec::IntoIter<TransitionId>)>,
    ) -> Result<ConditionId> {
        if let Some(&known) = self.known.get(&id) {
            return Ok(known);
        }
        let from = item(&self.file.transitions, id.0)?;
        let condition = self.esd.add_condition(Condition { evaluator: from.evaluator.clone(), ..Condition::default() });
        self.known.insert(id, condition);
        self.source.conditions.insert(condition, id);

        if let Some(subconditions) = self.subconditions(from)? {
            open.push((condition, subconditions.into_iter()));
            return Ok(condition);
        }
        let group = self.group;
        self.esd.conditions[condition.0].pass_commands =
            self.commands(&from.pass_events, |index| CommandPlace::Pass { condition, index })?;
        self.esd.conditions[condition.0].target_state = match from.target {
            None => None,
            Some(Target::State(state)) => {
                let id = item(&self.file.states, state.0)?.id;
                if !self.states.contains(&state) {
                    return unsupported(format_args!("machine {group} leads to state {id} of another machine."));
                }
                Some(i64::from(id))
            }
            Some(Target::Transition(_)) => {
                return unsupported(format_args!(
                    "machine {group} has a transition leading to a transition without host events."
                ));
            }
        };
        Ok(condition)
    }

    /// `None` for a transition without host events.
    fn subconditions(&self, from: &Transition) -> Result<Option<Vec<TransitionId>>> {
        let mut targets = vec![from.target];
        for id in &from.pass_events {
            if let Event::Host(event) = item(&self.file.events, id.0)? {
                targets.push(event.target);
            }
        }
        if targets.len() == 1 {
            return Ok(None);
        }
        let is_list = targets.len() == from.pass_events.len() + 1 && targets.pop() == Some(None);
        let transitions = targets.into_iter().map(|target| match target {
            Some(Target::Transition(id)) => Some(id),
            _ => None,
        });
        match transitions.collect::<Option<Vec<_>>>().filter(|_| is_list) {
            Some(transitions) => Ok(Some(transitions)),
            None => unsupported(format_args!("machine {} has a subcondition list of an unknown shape.", self.group)),
        }
    }
}

/// What in this ESD can't be written for Demon's Souls. A condition that several places have is looked at once.
pub fn problems(esd: &Esd) -> Vec<DlseProblem> {
    use DlseProblemKind as Kind;
    let mut problems = Vec::new();
    let mut seen = HashSet::new();
    for (&machine, states) in &esd.state_groups {
        if i32::try_from(machine).is_err() {
            problems.push(DlseProblem { kind: Kind::IdTooLarge, machine, state: None, detail: machine });
        }
        for (&id, state) in states {
            let mut add = |kind, detail| problems.push(DlseProblem { kind, machine, state: Some(id), detail });
            if i32::try_from(id).is_err() {
                add(Kind::IdTooLarge, id);
            }
            if !state.while_commands.is_empty() {
                add(Kind::WhileCommands, 0);
            }
            let check_commands = |commands: &[CommandCall], add: &mut dyn FnMut(Kind, i64)| {
                for command in commands {
                    if command.command_bank != 1 {
                        add(Kind::CommandBank, command.command_bank.into());
                    }
                    if command.arguments.len() > MAX_EVENT_ARGS {
                        add(Kind::TooManyArgs, command.arguments.len() as i64);
                    }
                }
            };
            check_commands(&state.entry_commands, &mut add);
            check_commands(&state.exit_commands, &mut add);

            let mut next: Vec<_> = state.conditions.iter().rev().copied().collect();
            while let Some(id) = next.pop() {
                let Some(condition) = esd.condition(id).filter(|_| seen.insert(id)) else { continue };
                if !condition.subconditions.is_empty() {
                    if !condition.pass_commands.is_empty() {
                        add(Kind::SubconditionsWithPassCommands, 0);
                    }
                    if condition.target_state.is_some() {
                        add(Kind::SubconditionsWithTarget, 0);
                    }
                    next.extend(condition.subconditions.iter().rev());
                    continue;
                }
                if let Some(target) = condition.target_state.filter(|target| !states.contains_key(target)) {
                    add(Kind::TargetOutsideMachine, target);
                }
                check_commands(&condition.pass_commands, &mut add);
            }
        }
    }
    problems
}

/// Whether the condition can take a subcondition: Demon's Souls keeps them in place of the target and the pass commands.
pub fn can_hold_subconditions(condition: &Condition) -> bool {
    !condition.subconditions.is_empty() || condition.target_state.is_none() && condition.pass_commands.is_empty()
}

/// With the source, what wasn't changed is written as it was read. A new file has none, and gets an estimated header.
pub fn from_esd(esd: &Esd, source: Option<&DlseSource>) -> Result<EsdDlse> {
    let problems = problems(esd);
    if let Some(first) = problems.first() {
        let more = match problems.len() {
            1 => String::new(),
            count => format!(" (and {} more)", count - 1),
        };
        return Err(Error::invalid_operation(format!("DES ESD: {first}{more}.")));
    }

    let mut from_transition = HashMap::new();
    for (&condition, &transition) in source.iter().flat_map(|source| &source.conditions) {
        from_transition.entry(transition).or_insert(condition);
    }
    let mut writer = Builder { esd, source, file: EsdDlse::default(), shared: HashMap::new() };
    for (&group, states) in &esd.state_groups {
        let first = writer.file.states.len();
        // The original files begin with the state that is listed first
        let mut map = Map { id: group as i32, states: Vec::new(), initial: None, transitions: Vec::new() };
        let mut ids = HashMap::new();
        for &id in states.keys() {
            let state = StateId(writer.file.states.len());
            writer.file.states.push(MapState { id: id as i32, ..MapState::default() });
            ids.insert(id, state);
            map.states.push(state);
        }
        map.initial = map.states.first().copied();

        let mut reached = IndexMap::new();
        for (index, (&id, state)) in states.iter().enumerate() {
            let place = |list| move |index| CommandPlace::State { group, state: id, list, index };
            let entry_events = writer.events(&state.entry_commands, place(CommandList::Entry));
            let exit_events = writer.events(&state.exit_commands, place(CommandList::Exit));
            let transitions = state
                .conditions
                .iter()
                .map(|&condition| writer.transition(condition, &ids, &mut reached))
                .collect::<Result<_>>()?;
            let id = id as i32;
            writer.file.states[first + index] = MapState { id, transitions, entry_events, exit_events };
        }

        // What still exists keeps its place in the list, and the rest follows as it is reached
        let original = source.and_then(|source| source.original.maps.iter().find(|original| original.id == map.id));
        let kept = original.into_iter().flat_map(|original| &original.transitions);
        let kept = kept.filter_map(|transition| reached.get(from_transition.get(transition)?).copied());
        let listed: IndexSet<TransitionId> = kept.chain(reached.values().copied()).collect();
        map.transitions = listed.into_iter().collect();
        writer.file.maps.push(map);
    }

    let mut file = writer.file;
    // It looks like a size in memory, so it is never lowered, only raised for what was added
    let estimate = estimate_header_a(&file);
    file.header_a = match source {
        None => round_up_16(estimate * 1.1),
        Some(DlseSource { original, .. }) => {
            let growth = estimate - estimate_header_a(original);
            let added = if growth > 0.0 { round_up_16(growth * 1.1) } else { 0 };
            original.header_a.wrapping_add(added)
        }
    };
    file.tail_value = source.map(|source| source.original.tail_value).unwrap_or_default();
    Ok(file)
}

struct Builder<'a> {
    esd: &'a Esd,
    source: Option<&'a DlseSource>,
    file: EsdDlse,
    /// The event of each original one that several places share.
    shared: HashMap<EventId, EventId>,
}

/// A transition whose subconditions are still being added.
struct OpenTransition<'a> {
    id: TransitionId,
    subconditions: std::slice::Iter<'a, ConditionId>,
    is_first: bool,
}

impl<'a> Builder<'a> {
    fn add_event(&mut self, event: Event) -> EventId {
        self.file.events.push(event);
        EventId(self.file.events.len() - 1)
    }

    fn events(&mut self, commands: &[CommandCall], place: impl Fn(usize) -> CommandPlace) -> Vec<EventId> {
        let event = |(index, command): (usize, &CommandCall)| {
            let origin = self.source.and_then(|source| {
                let id = *source.commands.get(&place(index))?;
                match source.original.events.get(id.0)? {
                    Event::External(event) if is_same(command, event) => Some(id),
                    _ => None,
                }
            });
            if let Some(known) = origin.and_then(|id| self.shared.get(&id)) {
                return *known;
            }
            let event = ExternalEvent { command_id: command.command_id, args: command.arguments.clone() };
            let id = self.add_event(Event::External(event));
            if let Some(origin) = origin {
                self.shared.insert(origin, id);
            }
            id
        };
        commands.iter().enumerate().map(event).collect()
    }

    fn transition(
        &mut self,
        id: ConditionId,
        states: &HashMap<i64, StateId>,
        reached: &mut IndexMap<ConditionId, TransitionId>,
    ) -> Result<TransitionId> {
        let mut open = Vec::new();
        let first = self.enter(id, states, reached, &mut open)?;
        while let Some(parent) = open.last_mut() {
            let (id, is_first) = (parent.id, std::mem::take(&mut parent.is_first));
            let target = match parent.subconditions.next() {
                Some(&condition) => Some(Target::Transition(self.enter(condition, states, reached, &mut open)?)),
                None => {
                    open.pop();
                    None
                }
            };
            if is_first {
                self.file.transitions[id.0].target = target;
            } else {
                let event = self.add_event(Event::Host(HostEvent { target }));
                self.file.transitions[id.0].pass_events.push(event);
            }
        }
        Ok(first)
    }

    fn enter(
        &mut self,
        id: ConditionId,
        states: &HashMap<i64, StateId>,
        reached: &mut IndexMap<ConditionId, TransitionId>,
        open: &mut Vec<OpenTransition<'a>>,
    ) -> Result<TransitionId> {
        if let Some(&known) = reached.get(&id) {
            return Ok(known);
        }
        let condition = item(&self.esd.conditions, id.0)?;
        let transition = TransitionId(self.file.transitions.len());
        reached.insert(id, transition);
        self.file.transitions.push(Transition { evaluator: condition.evaluator.clone(), ..Transition::default() });
        if !condition.subconditions.is_empty() {
            let subconditions = condition.subconditions.iter();
            open.push(OpenTransition { id: transition, subconditions, is_first: true });
            return Ok(transition);
        }
        let pass_events = self.events(&condition.pass_commands, |index| CommandPlace::Pass { condition: id, index });
        let target = match condition.target_state {
            None => None,
            Some(target) => match states.get(&target) {
                Some(&state) => Some(Target::State(state)),
                // `problems` looks at a condition of two machines only in the first
                None => {
                    return Err(Error::invalid_operation(format!(
                        "DES ESD: a condition that machines share leads to state {target}, which isn't in all of them."
                    )));
                }
            },
        };
        let to = &mut self.file.transitions[transition.0];
        (to.pass_events, to.target) = (pass_events, target);
        Ok(transition)
    }
}

fn is_same(command: &CommandCall, event: &ExternalEvent) -> bool {
    command.command_bank == 1 && command.command_id == event.command_id && command.arguments == event.args
}

fn round_up_16(value: f64) -> u32 {
    ((value / 16.0).ceil() * 16.0) as u32
}

/// An estimate of [`EsdDlse::header_a`], by least squares: at most 58 off for the original files.
pub fn estimate_header_a(file: &EsdDlse) -> f64 {
    let mut transitions: HashSet<TransitionId> = HashSet::new();
    let mut events: HashSet<EventId> = HashSet::new();
    let mut states = 0;
    for map in &file.maps {
        states += map.states.len();
        for state in map.states.iter().filter_map(|id| file.states.get(id.0)) {
            events.extend(state.entry_events.iter().chain(&state.exit_events));
            transitions.extend(&state.transitions);
        }
        transitions.extend(&map.transitions);
    }
    let mut bytecode = 0;
    for transition in transitions.iter().filter_map(|id| file.transitions.get(id.0)) {
        events.extend(&transition.pass_events);
        bytecode += transition.evaluator.len();
    }
    let (mut commands, mut host_events) = (0, 0);
    for event in events.iter().filter_map(|id| file.events.get(id.0)) {
        match event {
            Event::Host(_) => host_events += 1,
            Event::External(event) => {
                commands += 1;
                bytecode += event.args.iter().map(Vec::len).sum::<usize>();
            }
        }
    }
    let times = |factor: f64, count: usize| factor * count as f64;
    -65.0
        + times(106.0, file.maps.len())
        + times(57.0, states)
        + times(32.0, transitions.len())
        + times(8.5, host_events)
        + times(62.0, commands)
        + times(1.0, bytecode)
}
