use std::collections::HashSet;
use std::fmt::Display;

use crate::checker::{file_name, without_end};
use crate::formats::binder3::AnibndFile;
use crate::reader::GameFileReader;
use crate::work::Work;
use crate::{GameFile, GameReadReport, ReadError};

/// Effects (FXR) as the games from Dark Souls III on read them. These games check each file themselves and refuse it as a whole.
/// Elden Ring: 1420FF330 (header), 1420FF540 (turns offsets into pointers), 142128650 (the check), 1420C9D00 and 1420CFF30
/// (tables of curve and modifier types), 1420DEC60 (what each action type needs), 1420E1000 and 1420E1450 (build the effect
/// from its nodes), 142107B60 and 1421077D0 (state conditions).
pub(crate) struct FxrGameReader;

impl GameFileReader for FxrGameReader {
    fn name(&self) -> &'static str {
        "FxrGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".fxr").is_some())
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let Some(rules) = &report.game.fxr else { return Ok(()) };
        let Some(lists) = read_lists(file, rules, report)? else { return Ok(()) };
        let mut effect = Effect { file, report, rules, lists, seen: HashSet::new() };
        match effect.check_lists() {
            Ok(()) => effect.check_use(name),
            Err(Stop::Refused) => Ok(()),
            Err(Stop::Read(error)) => Err(error),
        }
    }
}

/// The effect ID the games take from a file name: "f", then digits (ER 140D9C570).
fn id_of(name: &str) -> Option<i32> {
    let (start, _) = file_name(name).split_once('.')?;
    let digits = start.strip_prefix(['f', 'F'])?;
    if !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The lists in the header of the file, in its order.
#[derive(Debug, Clone, Copy)]
enum List {
    StateLists,
    States,
    Conditions,
    Nodes,
    Configs,
    Actions,
    Properties,
    Modifiers,
    ModifierProperties,
    Blocks,
    Values,
}

/// The size of a record in each list, and the name of the list.
const LISTS: [(i64, &str); 11] = [
    (0x10, "state lists"),
    (0x10, "states"),
    (0x60, "conditions"),
    (0x30, "nodes"),
    (0x20, "configs"),
    (0x40, "actions"),
    (0x28, "properties"),
    (0x20, "modifiers"),
    (0x18, "modifier properties"),
    (0x10, "value blocks"),
    (4, "values"),
];

/// Where a list starts, and how many records it has.
type Lists = [(i64, i64); LISTS.len()];

/// The lists, all of them inside the file, or `None` when the game can't read it at all.
fn read_lists(file: GameFile, rules: &FxrRules, report: &mut GameReadReport) -> Result<Option<Lists>, ReadError> {
    let header = if rules.version == 4 { 0x70 } else { 0x88 };
    if !file.has(0, header) || !file.starts_with(b"FXR\0") || file.u8(8)? != 1 {
        report.fatal("FXR-Format", 0, "This is not an effect file of this game. The game would refuse it.");
        return Ok(None);
    }
    let version = file.u16(6)?;
    if i32::from(version) != rules.version {
        report.fatal(
            "FXR-Version",
            6,
            format!(
                "The file has format version {version}, but {} only takes {}. The game would refuse it, and the effect \
                 wouldn't show.",
                report.game.name, rules.version
            ),
        );
        return Ok(None);
    }

    let mut lists = [(0, 0); LISTS.len()];
    for (i, (size, name)) in LISTS.into_iter().enumerate() {
        let at = 0x10 + 8 * i as i64;
        let (start, count) = (i64::from(file.u32(at)?), i64::from(file.u32(at + 4)?));
        if !file.has(start, count * size) {
            report.fatal(
                "FXR-Data",
                at,
                format!(
                    "The list of {name} doesn't fit in the file. The game doesn't check this and will likely crash."
                ),
            );
            return Ok(None);
        }
        lists[i] = (start, count);
    }

    // Lists of effect IDs and the like. Nothing that loads or plays an effect was seen reading them.
    for at in (0x70..header).step_by(8) {
        if !file.has(file.u32(at)?.into(), i64::from(file.u32(at + 4)?) * 4) {
            report.notice(
                "FXR-End",
                at,
                "The file is cut short: one of its last lists doesn't fit. The game doesn't seem to use it.",
            );
        }
    }
    Ok(Some(lists))
}

/// Why the check of the lists ended early.
enum Stop {
    /// The game refuses the whole file, which is in the report
    Refused,
    Read(ReadError),
}

impl From<ReadError> for Stop {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

/// An effect whose lists are inside the file.
struct Effect<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    rules: &'static FxrRules,
    lists: Lists,
    /// The nodes that were looked at
    seen: HashSet<i64>,
}

/// What the game checks itself, list by list (ER 142128650).
impl Effect<'_, '_> {
    fn check_lists(&mut self) -> Result<(), Stop> {
        for at in self.records(List::StateLists) {
            self.part(at, 8, &[4], List::States, "A list of states")?;
        }
        for at in self.records(List::Properties) {
            self.curve(at)?;
            self.part(at, 0x18, &[0x20], List::Modifiers, "A property")?;
        }
        for at in self.records(List::Modifiers) {
            self.part(at, 0x10, &[8], List::Values, "A modifier")?;
            self.part(at, 0x18, &[0xC], List::ModifierProperties, "A modifier")?;
            self.modifier(at)?;
        }
        for at in self.records(List::ModifierProperties) {
            self.curve(at)?;
        }
        for at in self.records(List::Nodes) {
            self.part(at, 0x18, &[8], List::Configs, "A node")?;
            self.part(at, 0x20, &[0xC], List::Actions, "A node")?;
            self.part(at, 0x28, &[0x10], List::Nodes, "A node")?;
        }
        for at in self.records(List::Configs) {
            self.part(at, 0x10, &[8], List::Configs, "A config")?;
            self.part(at, 0x18, &[0xC], List::Actions, "A config")?;
        }
        for at in self.records(List::Actions) {
            self.action(at)?;
        }

        // The game doesn't check these two
        for at in self.records(List::States) {
            self.part(at, 8, &[4], List::Conditions, "A state")?;
        }
        for at in self.records(List::Blocks) {
            self.part(at, 0, &[8], List::Values, "A value block")?;
        }
        Ok(())
    }

    /// Where the records of a list are.
    fn records(&self, list: List) -> impl Iterator<Item = i64> {
        let ((start, count), (size, _)) = (self.lists[list as usize], LISTS[list as usize]);
        (0..count).map(move |i| start + i * size)
    }

    /// Checks the part of a list that belongs to the record at `at`. `offset` is where the record says where that part starts, and
    /// `counts` where it has the numbers that add up to its length.
    fn part(&mut self, at: i64, offset: i64, counts: &[i64], list: List, what: impl Display) -> Result<(), Stop> {
        let from = self.file.i64(at + offset)?;
        let mut count = 0;
        for more in counts {
            count += i64::from(self.file.u32(at + more)?);
        }
        let ((start, all), (size, name)) = (self.lists[list as usize], LISTS[list as usize]);
        let is_inside = if from == 0 {
            count == 0
        } else {
            from >= start
                && (from - start) % size == 0
                && count <= all
                && from.wrapping_add(count * size) <= start + all * size
        };
        if is_inside {
            return Ok(());
        }
        let why = format!("{what} points to {count} {name} that are not in the file's list of them.");
        Err(self.refuse("FXR-Data", at + offset, &why))
    }

    fn refuse(&mut self, rule: &'static str, at: i64, why: &str) -> Stop {
        let message = format!("{why} The game refuses the whole file, or crashes, and the effect won't show.");
        self.report.fatal(rule, at, message);
        Stop::Refused
    }

    fn curve(&mut self, at: i64) -> Result<(), Stop> {
        self.part(at, 0x10, &[8], List::Values, "A property")?;
        let kind = self.file.u16(at)?;
        let (channels, function) = (i64::from(kind & 0xF) + 1, kind >> 4 & 0xF);
        let (count, values) = (i64::from(self.file.u32(at + 8)?), self.file.i64(at + 0x10)?);

        let newest = if self.rules.split_curves { 7 } else { 6 };
        if channels > 4 || kind & !0x1073 != 0 || function > newest || kind & 0x1000 != 0 && function < 3 {
            let why = format!("A property has type 0x{kind:X}, which {} doesn't know.", self.report.game.name);
            return Err(self.refuse("FXR-Property", at, &why));
        }
        if function < 3 {
            return Ok(());
        }

        // Constants, then the number of keys (one for each channel in function 7), smallest and largest values, then the keys
        let head = if function == 7 { channels * 3 + 1 } else { channels * 2 + 1 };
        if count < head {
            let why = format!("A property of type 0x{kind:X} has {count} values, but needs at least {head}.");
            return Err(self.refuse("FXR-Property", at, &why));
        }
        let mut need = head;
        if function == 7 {
            for channel in 1..=channels {
                need += i64::from(self.file.u32(values.wrapping_add(channel * 4))?) * 4;
            }
        } else {
            let for_each_key = if function < 5 { channels + 1 } else { channels * 3 + 1 };
            need += i64::from(self.file.u32(values)?) * for_each_key;
        }
        if count == need {
            return Ok(());
        }
        let why = format!("A property of type 0x{kind:X} has {count} values, but {need} go with its number of keys.");
        Err(self.refuse("FXR-Property", at, &why))
    }

    fn modifier(&mut self, at: i64) -> Result<(), Stop> {
        let kind = i32::from(self.file.u16(at)?);
        let channels = (kind & 0xF) as u32 + 1;
        if channels > 4 || !self.rules.modifier_kinds.contains(&(kind >> 4)) {
            let why = format!("A modifier has type 0x{kind:X}, which {} doesn't know.", self.report.game.name);
            return Err(self.refuse("FXR-Modifier", at, &why));
        }
        let (values, properties) = match kind >> 4 {
            0xD05 | 0xF05 => (channels * 2, 0),
            0xD08 => (channels * 3, 0),
            _ => (1, 1),
        };
        let (own_values, own_properties) = (self.file.u32(at + 8)?, self.file.u32(at + 0xC)?);
        if own_values >= values && own_properties >= properties {
            return Ok(());
        }
        let why = format!(
            "A modifier of type 0x{kind:X} has {own_values} values and {own_properties} properties, but needs at least \
             {values} and {properties}."
        );
        Err(self.refuse("FXR-Modifier", at, &why))
    }

    fn action(&mut self, at: i64) -> Result<(), Stop> {
        let kind = i32::from(self.file.u16(at)?);
        let what = format_args!("An action of type {kind}");
        self.part(at, 0x20, &[8, 0x14], List::Values, what)?;
        self.part(at, 0x28, &[0xC, 0x18], List::Blocks, what)?;
        self.part(at, 0x30, &[0x10, 0x1C], List::Properties, what)?;

        // The game skips a type its list doesn't have, and many of its own effects use some: whatever uses those reads them itself
        let Some(needed) = self.rules.action(kind) else { return Ok(()) };
        let own = [self.file.u32(at + 8)?, self.file.u32(at + 0xC)?, self.file.u32(at + 0x10)?];
        if own.iter().zip(needed).all(|(own, needed)| *own >= needed) {
            return Ok(());
        }
        let why = format!(
            "{what} has {} values, {} value blocks and {} properties, but {} needs at least {}, {} and {}.",
            own[0], own[1], own[2], self.report.game.name, needed[0], needed[1], needed[2]
        );
        Err(self.refuse("FXR-Action", at, &why))
    }
}

/// What the game relies on when it plays the effect.
impl Effect<'_, '_> {
    fn check_use(&mut self, name: &str) -> Result<(), ReadError> {
        self.check_id(name)?;

        // More than one version of the effect: the game picks one by a setting (ER 1420FB6E0, 1420FB780)
        let versions = i64::from(self.file.u32(0x68)?).max(1);
        let [(nodes, node_count), (states, state_count)] =
            [List::Nodes, List::StateLists].map(|list| self.lists[list as usize]);
        if node_count < versions || state_count < versions {
            self.report.fatal(
                "FXR-Data",
                0x68,
                "The effect has no first node or no list of states. The game doesn't check this and will likely crash.",
            );
            return Ok(());
        }

        for version in 0..versions {
            let root = nodes + version * 0x30;
            let kind = self.file.u16(root)?;
            if kind == 2000 {
                self.check_nodes(root)?;
            } else {
                self.report.fatal(
                    "FXR-Root",
                    root,
                    format!(
                        "The first node has type {kind}, but the game only plays an effect that starts with a node of type \
                         2000. The effect won't show."
                    ),
                );
            }
            self.check_states(states + version * 0x10)?;
        }
        Ok(())
    }

    fn check_id(&mut self, name: &str) -> Result<(), ReadError> {
        let id = self.file.i32(0xC)?;
        let used = id_of(name).unwrap_or(id);
        // ER 1420E1000, but not 142109630. The games have some of these.
        if matches!(used, 0 | 2000..3000) {
            self.report.notice(
                "FXR-Id",
                0xC,
                format!(
                    "The effect has the ID {used}. The game doesn't play the IDs 0 and 2000 to 2999 on their own, only as \
                     part of another effect."
                ),
            );
        } else if used != id {
            self.report.notice(
                "FXR-Id",
                0xC,
                format!("The file is named for effect {used}, but says it is effect {id}. The game goes by the name."),
            );
        }
        Ok(())
    }

    /// The nodes below this one, each before its own children.
    fn check_nodes(&mut self, root: i64) -> Result<(), ReadError> {
        // The next node and how many are left, for the children of each node down to the current one
        let mut open = vec![(root, 1)];
        while let Some((next, left)) = open.last_mut() {
            if *left == 0 {
                open.pop();
                continue;
            }
            let at = *next;
            *next = at.wrapping_add(0x30);
            *left -= 1;
            if self.check_node(at)? {
                open.push((self.file.i64(at + 0x28)?, self.file.u32(at + 0x10)?));
            }
        }
        Ok(())
    }

    /// Whether the game goes on to the node's children.
    fn check_node(&mut self, at: i64) -> Result<bool, ReadError> {
        if !self.seen.insert(at) {
            self.file.count(Work::MESSAGE)?;
            self.report.fatal(
                "FXR-SharedNode",
                at,
                "A node is below itself, or in two places. If it is below itself, the game never finishes loading the \
                 effect.",
            );
            return Ok(false);
        }
        match self.file.u16(at)? {
            2000 => Ok(true),
            2001 => self.check_reference(at),
            kind @ (2002 | 2200 | 2202) => self.check_state_map(at, kind),
            // ER 1420E1450
            kind => {
                self.report.wrong(
                    "FXR-NodeType",
                    at,
                    format!(
                        "A node has type {kind}, which the game doesn't know. The node and everything below it won't show."
                    ),
                );
                Ok(false)
            }
        }
    }

    /// The game uses the first action of a node without a check (ER 1421099D0).
    fn check_reference(&mut self, at: i64) -> Result<bool, ReadError> {
        let action = self.file.i64(at + 0x20)?;
        if self.file.u32(at + 0xC)? > 0 && self.file.u32(action.wrapping_add(8))? > 0 {
            return Ok(true);
        }
        self.report.fatal(
            "FXR-Reference",
            at,
            "A node that shows another effect doesn't say which. The game will likely crash when it plays this effect.",
        );
        Ok(false)
    }

    /// As [`Self::check_reference`], for the other types of nodes.
    fn check_state_map(&mut self, at: i64, kind: u16) -> Result<bool, ReadError> {
        let action = self.file.i64(at + 0x20)?;
        // ER 1420D49B0
        if self.file.u32(at + 0xC)? == 0 || self.file.u32(action.wrapping_add(0xC))? == 0 {
            self.report.fatal(
                "FXR-StateMap",
                at,
                format!(
                    "A node of type {kind} doesn't say which config each state uses. The game will likely crash when it \
                     plays this effect."
                ),
            );
            return Ok(false);
        }

        let block = self.file.i64(action.wrapping_add(0x28))?;
        let states = self.file.u32(block.wrapping_add(8))?;
        // ER 1420D3D10
        if states == 0 {
            self.report.wrong(
                "FXR-StateMap",
                at,
                format!(
                    "A node of type {kind} has an empty list of configs for its states. The node and everything below it \
                     won't show."
                ),
            );
            return Ok(false);
        }

        let (list, configs) = (self.file.i64(block)?, self.file.u32(at + 8)?);
        for state in 0..i64::from(states) {
            let at = list.wrapping_add(state * 4);
            let config = self.file.u32(at)?;
            // ER 1420D63E0 compares with the wrong count
            if config < states && config >= configs {
                self.file.count(Work::MESSAGE)?;
                self.report.wrong(
                    "FXR-StateMap",
                    at,
                    format!(
                        "State {state} of a node uses config {config}, but the node has {configs}. The game doesn't check \
                         this, and reads whatever follows."
                    ),
                );
            }
        }
        Ok(true)
    }

    fn check_states(&mut self, list: i64) -> Result<(), ReadError> {
        let (states, count) = (self.file.i64(list + 8)?, self.file.u32(list + 4)?);
        if count == 0 {
            self.report.wrong("FXR-NoState", list, "The effect has no states. The game ends it as soon as it starts.");
        }
        for index in 0..i64::from(count) {
            let state = states.wrapping_add(index * 0x10);
            let (count, conditions) = (self.file.u32(state.wrapping_add(4))?, self.file.i64(state.wrapping_add(8))?);
            for i in 0..i64::from(count) {
                self.check_condition(conditions.wrapping_add(i * 0x60), index)?;
            }
        }
        Ok(())
    }

    fn check_condition(&mut self, at: i64, state: i64) -> Result<(), ReadError> {
        self.file.count(3 * Work::MESSAGE)?;
        let operator = self.file.u16(at)?;
        // ER 142107DE0
        if operator > 11 {
            self.report.wrong(
                "FXR-Condition",
                at,
                format!(
                    "A condition of state {state} compares in a way the game doesn't know ({operator}). It is never true."
                ),
            );
        }
        for side in [at + 0x10, at + 0x38] {
            if !matches!(self.file.i16(side)?, -4 | -3) {
                continue;
            }
            // ER 1421077D0
            let value = self.file.i64(side + 0x10)?;
            if value <= 0 || !self.file.has(value, 4) {
                self.report.fatal(
                    "FXR-Condition",
                    side,
                    format!(
                        "A condition of state {state} needs a value, but has none. The game will likely crash when it plays \
                         this effect."
                    ),
                );
            }
        }
        Ok(())
    }
}

/// What only shows with the whole archive: the game doesn't load an effect without a resource list of the same name
/// (ER 140D93B00, 140CE7950).
pub(crate) struct FfxbndGameReader;

impl GameFileReader for FfxbndGameReader {
    fn name(&self) -> &'static str {
        "FfxbndGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        // The archive is made like an anibnd
        Ok(without_end(name, ".ffxbnd").is_some() && AnibndFile::handles(".anibnd", file)?)
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if !report.game.fxr.is_some_and(|rules| rules.resource_lists) {
            return Ok(());
        }
        let files = AnibndFile::read(file)?;
        let with_end = |end| files.iter().filter(move |file| without_end(file.name(), end).is_some());
        let lists: HashSet<_> = with_end(".ffxreslist").filter_map(|list| id_of(list.name())).collect();

        for effect in with_end(".fxr") {
            let name = effect.name();
            match id_of(name) {
                None => report.wrong(
                    "FXR-Name",
                    effect.data,
                    format!(
                        "{name} is not named like an effect (\"f\", then the ID as digits). The game can't load it."
                    ),
                ),
                Some(id) if !lists.contains(&id) => report.wrong(
                    "FXR-ResourceList",
                    effect.data,
                    format!(
                        "{name} has no resource list (f{id:09}.ffxreslist) in this archive. The game doesn't load the effect \
                         without one, so it won't show."
                    ),
                ),
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// What a game's effect reader takes.
#[derive(Debug, Clone, Copy)]
pub struct FxrRules {
    /// The format version, the only one the game takes
    pub version: i32,
    /// Every action type the game knows, with the least number of values, value blocks and properties it needs
    pub actions: &'static [(i32, [u32; 3])],
    /// The modifier types without their last digit, which is the number of channels less one
    pub modifier_kinds: &'static [i32],
    /// Whether the game knows curve kind 7, with keys for each channel
    pub split_curves: bool,
    /// Whether the game needs a .ffxreslist beside each effect
    pub resource_lists: bool,
}

impl FxrRules {
    /// What an action of this type needs at least, if the game knows it.
    fn action(&self, kind: i32) -> Option<[u32; 3]> {
        let at = self.actions.binary_search_by_key(&kind, |(known, _)| *known).ok()?;
        Some(self.actions[at].1)
    }
}

impl FxrRules {
    pub(crate) const ER: Self = Self {
        version: 5,
        actions: &[
            (1, [3, 0, 4]),
            (11, [0, 0, 0]),
            (15, [0, 0, 1]),
            (34, [1, 0, 6]),
            (35, [6, 0, 0]),
            (36, [12, 0, 0]),
            (46, [2, 0, 0]),
            (55, [2, 0, 3]),
            (60, [2, 0, 3]),
            (64, [2, 0, 4]),
            (65, [3, 0, 5]),
            (83, [3, 0, 5]),
            (84, [2, 0, 4]),
            (105, [3, 0, 5]),
            (106, [4, 0, 6]),
            (113, [4, 0, 10]),
            (120, [3, 0, 3]),
            (121, [3, 0, 4]),
            (122, [4, 0, 5]),
            (123, [4, 0, 9]),
            (200, [0, 0, 0]),
            (201, [0, 1, 0]),
            (300, [1, 0, 4]),
            (301, [2, 0, 3]),
            (399, [0, 0, 0]),
            (400, [1, 0, 0]),
            (401, [1, 0, 2]),
            (402, [1, 0, 3]),
            (403, [1, 0, 1]),
            (404, [2, 0, 3]),
            (405, [2, 0, 2]),
            (500, [0, 0, 0]),
            (501, [0, 0, 2]),
            (502, [0, 0, 3]),
            (503, [0, 0, 3]),
            (600, [5, 0, 6]),
            (601, [3, 0, 8]),
            (602, [3, 0, 10]),
            (603, [18, 0, 25]),
            (604, [17, 0, 42]),
            (605, [20, 0, 27]),
            (606, [17, 0, 16]),
            (607, [14, 0, 17]),
            (608, [5, 0, 10]),
            (609, [2, 0, 10]),
            (731, [1, 0, 2]),
            (732, [2, 0, 2]),
            (733, [1, 0, 2]),
            (734, [2, 0, 2]),
            (10000, [161, 0, 21]),
            (10001, [161, 0, 21]),
            (10008, [102, 0, 14]),
            (10009, [102, 0, 14]),
            (10012, [14, 0, 16]),
            (10014, [57, 0, 12]),
            (10015, [17, 0, 18]),
            (10300, [61, 0, 1]),
            (10301, [39, 0, 1]),
            (10303, [52, 0, 4]),
            (11000, [19, 0, 11]),
            (20000, [29, 0, 2]),
        ],
        modifier_kinds: &[0xD05, 0xF05, 0xE06, 0xE07, 0xD08],
        split_curves: false,
        resource_lists: true,
    };
}

impl FxrRules {
    pub(crate) const NR: Self = Self {
        version: 5,
        actions: &[
            (1, [3, 0, 4]),
            (11, [0, 0, 0]),
            (15, [0, 0, 1]),
            (34, [1, 0, 6]),
            (35, [6, 0, 0]),
            (36, [12, 0, 0]),
            (46, [2, 0, 0]),
            (60, [2, 0, 3]),
            (64, [2, 0, 4]),
            (65, [3, 0, 5]),
            (75, [3, 0, 0]),
            (81, [2, 0, 0]),
            (83, [3, 0, 5]),
            (84, [2, 0, 4]),
            (105, [3, 0, 5]),
            (106, [4, 0, 6]),
            (120, [3, 0, 3]),
            (121, [3, 0, 4]),
            (122, [4, 0, 5]),
            (123, [4, 0, 9]),
            (200, [0, 0, 0]),
            (201, [0, 1, 0]),
            (301, [2, 0, 3]),
            (399, [0, 0, 0]),
            (400, [1, 0, 0]),
            (401, [1, 0, 2]),
            (402, [1, 0, 3]),
            (403, [1, 0, 1]),
            (404, [2, 0, 3]),
            (405, [2, 0, 2]),
            (500, [0, 0, 0]),
            (501, [0, 0, 2]),
            (502, [0, 0, 3]),
            (503, [0, 0, 3]),
            (600, [5, 0, 6]),
            (601, [3, 0, 8]),
            (602, [3, 0, 10]),
            (603, [18, 0, 25]),
            (604, [17, 0, 42]),
            (605, [20, 0, 27]),
            (606, [17, 0, 16]),
            (607, [14, 0, 17]),
            (608, [5, 0, 10]),
            (609, [2, 0, 10]),
            (731, [1, 0, 2]),
            (732, [2, 0, 2]),
            (733, [1, 0, 2]),
            (734, [2, 0, 2]),
            (800, [4, 0, 0]),
            (801, [5, 0, 0]),
            (802, [6, 0, 0]),
            (803, [6, 0, 0]),
            (10000, [161, 0, 21]),
            (10001, [161, 0, 21]),
            (10008, [102, 0, 14]),
            (10009, [102, 0, 14]),
            (10012, [14, 0, 16]),
            (10013, [5, 0, 0]),
            (10014, [57, 0, 12]),
            (10015, [17, 0, 18]),
            (10200, [9, 0, 0]),
            (10300, [61, 0, 1]),
            (10302, [7, 0, 0]),
            (10303, [52, 0, 4]),
            (11000, [19, 0, 11]),
            (20000, [66, 0, 6]),
        ],
        modifier_kinds: &[0xD05, 0xF05, 0xE06, 0xE07, 0xD08],
        split_curves: true,
        resource_lists: true,
    };
}

impl FxrRules {
    pub(crate) const AC6: Self = Self {
        version: 5,
        actions: &[
            (1, [3, 0, 4]),
            (11, [0, 0, 0]),
            (15, [0, 0, 1]),
            (34, [1, 0, 6]),
            (35, [6, 0, 0]),
            (36, [12, 0, 0]),
            (46, [2, 0, 0]),
            (55, [2, 0, 3]),
            (60, [2, 0, 3]),
            (64, [2, 0, 4]),
            (65, [3, 0, 5]),
            (83, [3, 0, 5]),
            (84, [2, 0, 4]),
            (105, [3, 0, 5]),
            (106, [4, 0, 6]),
            (113, [4, 0, 10]),
            (120, [3, 0, 3]),
            (121, [3, 0, 4]),
            (122, [4, 0, 5]),
            (123, [4, 0, 9]),
            (200, [0, 0, 0]),
            (201, [0, 1, 0]),
            (300, [1, 0, 4]),
            (301, [2, 0, 3]),
            (399, [0, 0, 0]),
            (400, [1, 0, 0]),
            (401, [1, 0, 2]),
            (402, [1, 0, 3]),
            (403, [1, 0, 1]),
            (404, [2, 0, 3]),
            (405, [2, 0, 2]),
            (500, [0, 0, 0]),
            (501, [0, 0, 2]),
            (502, [0, 0, 3]),
            (503, [0, 0, 3]),
            (600, [5, 0, 6]),
            (601, [3, 0, 8]),
            (602, [3, 0, 10]),
            (603, [18, 0, 25]),
            (604, [17, 0, 42]),
            (605, [20, 0, 27]),
            (606, [17, 0, 16]),
            (607, [14, 0, 17]),
            (608, [5, 0, 10]),
            (609, [2, 0, 10]),
            (731, [1, 0, 2]),
            (732, [2, 0, 2]),
            (733, [1, 0, 2]),
            (734, [2, 0, 2]),
            (800, [3, 0, 0]),
            (801, [4, 0, 0]),
            (802, [5, 0, 0]),
            (803, [5, 0, 0]),
            (10000, [161, 0, 21]),
            (10001, [161, 0, 21]),
            (10008, [102, 0, 14]),
            (10009, [102, 0, 14]),
            (10012, [14, 0, 16]),
            (10014, [57, 0, 12]),
            (10015, [17, 0, 18]),
            (10300, [61, 0, 1]),
            (10301, [39, 0, 1]),
            (10303, [52, 0, 4]),
            (11000, [19, 0, 11]),
            (20000, [66, 0, 6]),
        ],
        modifier_kinds: &[0xD05, 0xF05, 0xE06, 0xE07, 0xD08],
        split_curves: true,
        resource_lists: true,
    };
}

impl FxrRules {
    pub(crate) const SDT: Self = Self {
        version: 5,
        actions: &[
            (1, [3, 0, 4]),
            (11, [0, 0, 0]),
            (15, [0, 0, 1]),
            (34, [1, 0, 6]),
            (35, [6, 0, 0]),
            (36, [12, 0, 0]),
            (46, [2, 0, 0]),
            (55, [2, 0, 3]),
            (60, [2, 0, 3]),
            (64, [2, 0, 4]),
            (65, [3, 0, 5]),
            (83, [3, 0, 5]),
            (84, [2, 0, 4]),
            (105, [3, 0, 5]),
            (106, [4, 0, 6]),
            (113, [4, 0, 10]),
            (120, [3, 0, 3]),
            (121, [3, 0, 4]),
            (122, [4, 0, 5]),
            (123, [4, 0, 9]),
            (200, [0, 0, 0]),
            (201, [0, 1, 0]),
            (300, [1, 0, 4]),
            (301, [2, 0, 3]),
            (399, [0, 0, 0]),
            (400, [1, 0, 0]),
            (401, [1, 0, 2]),
            (402, [1, 0, 3]),
            (403, [1, 0, 1]),
            (404, [2, 0, 3]),
            (405, [2, 0, 2]),
            (500, [0, 0, 0]),
            (501, [0, 0, 2]),
            (502, [0, 0, 3]),
            (503, [0, 0, 3]),
            (600, [3, 0, 6]),
            (601, [1, 0, 8]),
            (602, [1, 0, 10]),
            (603, [15, 0, 25]),
            (604, [14, 0, 42]),
            (605, [17, 0, 27]),
            (606, [14, 0, 16]),
            (607, [12, 0, 17]),
            (608, [3, 0, 10]),
            (609, [2, 0, 10]),
            (731, [1, 0, 2]),
            (732, [2, 0, 2]),
            (733, [1, 0, 2]),
            (734, [2, 0, 2]),
            (10000, [161, 0, 21]),
            (10003, [30, 0, 10]),
            (10008, [102, 0, 14]),
            (10012, [14, 0, 16]),
            (10014, [57, 0, 12]),
            (10300, [61, 0, 1]),
            (10301, [39, 0, 1]),
            (10303, [52, 0, 4]),
            (11000, [19, 0, 11]),
        ],
        modifier_kinds: &[0xD05, 0xF05, 0xE06, 0xE07],
        split_curves: false,
        resource_lists: false,
    };
}

impl FxrRules {
    pub(crate) const DS3: Self = Self {
        version: 4,
        actions: &[
            (1, [3, 0, 4]),
            (11, [0, 0, 0]),
            (15, [0, 0, 1]),
            (34, [1, 0, 6]),
            (35, [6, 0, 0]),
            (36, [12, 0, 0]),
            (46, [2, 0, 0]),
            (55, [2, 0, 3]),
            (60, [2, 0, 3]),
            (64, [2, 0, 4]),
            (65, [3, 0, 5]),
            (83, [3, 0, 5]),
            (84, [2, 0, 4]),
            (105, [3, 0, 5]),
            (106, [4, 0, 6]),
            (113, [4, 0, 10]),
            (120, [3, 0, 3]),
            (121, [3, 0, 4]),
            (122, [4, 0, 5]),
            (123, [4, 0, 9]),
            (200, [0, 0, 0]),
            (201, [0, 1, 0]),
            (300, [2, 0, 3]),
            (301, [2, 0, 3]),
            (399, [0, 0, 0]),
            (400, [1, 0, 0]),
            (401, [1, 0, 2]),
            (402, [1, 0, 3]),
            (403, [1, 0, 1]),
            (404, [2, 0, 3]),
            (500, [0, 0, 0]),
            (501, [0, 0, 2]),
            (502, [0, 0, 3]),
            (503, [0, 0, 3]),
            (600, [5, 0, 4]),
            (601, [2, 0, 7]),
            (602, [2, 0, 9]),
            (603, [17, 0, 23]),
            (604, [15, 0, 41]),
            (605, [19, 0, 25]),
            (606, [16, 0, 14]),
            (607, [13, 0, 16]),
            (608, [5, 0, 8]),
            (609, [2, 0, 10]),
            (10000, [161, 0, 21]),
            (10002, [31, 0, 11]),
            (10003, [30, 0, 10]),
            (10008, [102, 0, 14]),
            (10012, [16, 0, 14]),
            (10300, [52, 0, 1]),
            (10301, [39, 0, 1]),
            (11000, [8, 0, 8]),
            (11002, [3, 0, 6]),
        ],
        modifier_kinds: &[0xD05, 0xF05, 0xE06],
        split_curves: false,
        resource_lists: false,
    };
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use super::*;
    use crate::GameReadProfile;

    #[test]
    fn rules_are_those_of_csharp() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fxr_rules.json");
        let games: Vec<(Game, i32, String, Vec<i32>, bool, bool)> =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(games.len(), 5);
        for (game, version, table, kinds, split_curves, resource_lists) in games {
            let rules = GameReadProfile::of(game).unwrap().fxr.unwrap();
            let actions = rules.actions.iter();
            let actions: Vec<_> = actions.map(|(kind, [a, b, c])| format!("{kind}:{a}/{b}/{c}")).collect();
            assert_eq!(actions.join(" "), table, "{game:?}");
            assert_eq!(
                (rules.version, rules.modifier_kinds, rules.split_curves, rules.resource_lists),
                (version, &kinds[..], split_curves, resource_lists),
                "{game:?}"
            );
            // They are searched by halving the list
            assert!(rules.actions.is_sorted_by(|a, b| a.0 < b.0), "{game:?}");
        }
    }

    #[test]
    fn effect_ids_come_from_names() {
        for (name, id) in [
            ("f000523001.fxr", Some(523001)),
            (r"sfx\effect\F7.fxr.dcx", Some(7)),
            ("f.fxr", None),
            ("f5", None),
            ("f-5.fxr", None),
            ("s5.fxr", None),
            ("f2147483648.fxr", None),
        ] {
            assert_eq!(id_of(name), id, "{name}");
        }
    }
}
