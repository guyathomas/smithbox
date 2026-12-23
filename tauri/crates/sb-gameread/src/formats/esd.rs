use std::collections::{HashMap, HashSet};
use std::fmt::{self, Display, Formatter};

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// Values an expression can hold at once: ER 14208A4E0
const STACK_SIZE: i64 = 64;

/// The end of the header, which offsets count from. The game refuses a file that has it elsewhere.
const START: i64 = 0x6C;

/// State machines (ESD: talk scripts, and AI, menus and characters in the older games) as the games read them. Elden Ring:
/// 142627860 (header), 142627D50 and 142628510 (turn offsets into pointers), 142089170 (starts a machine), 14208B8C0
/// (conditions), 14208C690 and 14208C4C0 (commands), 14206E590 with the table at 143C4C760 (expressions).
/// Whether the game knows a command or function is not checked.
pub(crate) struct EsdGameReader;

impl GameFileReader for EsdGameReader {
    fn name(&self) -> &'static str {
        "EsdGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".esd").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        match report.game.esd_version {
            Some(version) => StateMachines::new(file, report).run(version),
            None => Ok(()),
        }
    }
}

/// The parts of the file, in their order.
#[derive(Debug, Clone, Copy)]
enum Part {
    Machines,
    States,
    Conditions,
    Commands,
    Arguments,
}

const PARTS: [&str; 5] = ["machines", "states", "conditions", "commands", "arguments"];

#[derive(Clone, Copy, Default)]
struct List {
    start: i64,
    count: i64,
    /// Of one record
    size: i64,
}

/// How messages name a machine.
#[derive(Clone, Copy)]
struct MachineName(i32);

impl Display for MachineName {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self.0 {
            id @ ..0 => write!(f, "x{}", id.wrapping_sub(i32::MIN)),
            id => write!(f, "{id}"),
        }
    }
}

/// How messages name a state.
#[derive(Clone, Copy)]
struct StateName {
    id: i64,
    machine: MachineName,
}

impl Display for StateName {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "State {} of the machine {}", self.id, self.machine)
    }
}

/// The links to the conditions of a state, or to those inside a condition, that are still to be followed.
struct Links {
    /// The condition they are inside
    condition: Option<i64>,
    next: i64,
    left: i64,
}

struct StateMachines<'a> {
    file: GameFile<'a>,
    report: &'a mut GameReadReport,
    wide: bool,
    /// How many bytes a number or an offset takes
    size: i64,
    lists: [List; 5],
    links: List,
    end: i64,
    /// The IDs of all machines, also those that are still to be read
    ids: HashSet<i32>,
    machines: HashSet<i32>,
    states: HashSet<i64>,
    /// The conditions that were met, and whether what is inside them is still being read
    conditions: HashMap<i64, bool>,
    /// Calls of machines that are not in the file: where, which, and in what state. Only those that the report keeps, because
    /// states that share their commands can make a small file have millions
    missing: Vec<(i64, i32, StateName)>,
    /// How many of them there are
    missing_count: usize,
}

impl<'a> StateMachines<'a> {
    fn new(file: GameFile<'a>, report: &'a mut GameReadReport) -> Self {
        let wide = report.game.esd_is_wide;
        Self {
            file,
            report,
            wide,
            size: if wide { 8 } else { 4 },
            lists: Default::default(),
            links: List::default(),
            end: 0,
            ids: HashSet::new(),
            machines: HashSet::new(),
            states: HashSet::new(),
            conditions: HashMap::new(),
            missing: Vec::new(),
            missing_count: 0,
        }
    }

    fn value(&self, at: i64) -> Result<i64, ReadError> {
        if self.wide {
            self.file.i64(at)
        } else {
            Ok(self.file.i32(at)?.into())
        }
    }

    fn run(mut self, version: i32) -> Result<(), ReadError> {
        if !self.header(version)? || !self.parts()? {
            return Ok(());
        }
        let machines = self.lists[Part::Machines as usize];
        for i in 0..machines.count {
            self.ids.insert(self.value(machines.start + i * machines.size)? as i32);
        }
        for i in 0..machines.count {
            self.machine(machines.start + i * machines.size)?;
        }

        // The game looks in the file, then in the others it has loaded, and uses the result without a check (ER 142089E70)
        for (from, id, state) in self.missing {
            self.report.wrong(
                "ESD-MissingMachine",
                from,
                format!(
                    "{state} calls the machine {}, which is not in this file. The game will likely crash there, unless \
                     another file it has loaded has that machine.",
                    MachineName(id)
                ),
            );
        }
        // Also those that were not kept
        if let Some(count) = self.report.counts.get_mut("ESD-MissingMachine") {
            *count = self.missing_count;
        }
        Ok(())
    }

    /// False when the game wouldn't take the file.
    fn header(&mut self, version: i32) -> Result<bool, ReadError> {
        let file = self.file;
        let magic = if self.wide { b"fsSL" } else { b"fSSL" };
        if !file.has(0, START) || !file.starts_with(magic) || file.u32(4)? > 1 {
            self.report.fatal(
                "ESD-Format",
                0,
                "This is not a state machine file of this game. The game would refuse it.",
            );
            return Ok(false);
        }

        let found = file.i32(8)?;
        if found != version || file.i32(0xC)? != version {
            self.report.fatal(
                "ESD-Version",
                8,
                format!(
                    "The file has format version {found}, but {} only takes {version}. The game would refuse it.",
                    self.report.game.name
                ),
            );
            return Ok(false);
        }

        self.end = START + i64::from(file.u32(0x14)?);
        if file.i32(0x10)? != 0x54 || file.i32(0x18)? != 6 || self.end > file.len() {
            self.report.fatal(
                "ESD-Data",
                0x10,
                "The file is cut short, or its header is damaged. The game would refuse it, or crash.",
            );
            return Ok(false);
        }
        Ok(true)
    }

    /// Finds the lists. False when one isn't where it has to be.
    fn parts(&mut self) -> Result<bool, ReadError> {
        let file = self.file;
        let sizes = if self.wide { [0x20, 0x48, 0x38, 0x18, 0x10] } else { [0x10, 0x24, 0x1C, 0x10, 8] };

        // The parts follow each other: the game doesn't use their offsets
        let mut at = i64::from(file.u32(0x1C)?).wrapping_mul(file.u32(0x20)?.into()).wrapping_add(START);
        for (i, size) in sizes.into_iter().enumerate() {
            let field = 0x24 + i as i64 * 8;
            let list = List { start: at, count: file.i32(field + 4)?.into(), size };
            let end = at.wrapping_add(list.count * size);
            if i64::from(file.i32(field)?) != size || list.count < 0 || end > self.end {
                self.report.fatal(
                    "ESD-Data",
                    field,
                    format!(
                        "The list of {} doesn't fit in the file. The game doesn't check this and will likely crash.",
                        PARTS[i]
                    ),
                );
                return Ok(false);
            }
            self.lists[i] = list;
            at = end;
        }

        self.links = List { start: at, count: file.i32(0x50)?.into(), size: self.size };
        if self.links.count < 0
            || at.wrapping_add(self.links.count * self.size) > self.end
            || self.links.count > 0 && START + i64::from(file.u32(0x4C)?) != at
        {
            self.report.fatal(
                "ESD-Data",
                0x4C,
                "The list of condition links is not where the game expects it. The game doesn't check this and will likely \
                 crash.",
            );
            return Ok(false);
        }
        Ok(true)
    }

    /// Where records of a part are that an offset points at. `None` when there are none to read.
    ///
    /// Only records in the lists get their offsets turned into pointers, so any other place is a crash.
    fn records(
        &mut self,
        part: Part,
        offset: i64,
        count: i64,
        from: i64,
        what: impl Display,
    ) -> Result<Option<i64>, ReadError> {
        if count == 0 {
            return Ok(None);
        }
        let list = self.lists[part as usize];
        let at = START.wrapping_add(offset);
        let into = at.wrapping_sub(list.start);
        let index = into / list.size;
        if count > 0 && into >= 0 && into % list.size == 0 && index < list.count && count <= list.count - index {
            return Ok(Some(at));
        }
        self.report.fatal(
            "ESD-Data",
            from,
            format!(
                "{what} has {} outside their list in the file. The game doesn't check this and will likely crash.",
                PARTS[part as usize]
            ),
        );
        Ok(None)
    }

    fn machine(&mut self, at: i64) -> Result<(), ReadError> {
        let id = self.value(at)? as i32;
        let name = MachineName(id);
        if !self.machines.insert(id) {
            self.report.wrong(
                "ESD-SharedMachine",
                at,
                format!("The file has the machine {name} twice. The game only uses the first."),
            );
        }

        let states = self.value(at + self.size)?;
        let count = self.value(at + self.size * 2)?;
        let initial = self.value(at + self.size * 3)?;
        if count <= 0 || initial < 0 {
            self.report.fatal(
                "ESD-NoState",
                at,
                format!("The machine {name} has no state to start in. The game will crash when it starts."),
            );
            return Ok(());
        }
        let what = format_args!("The machine {name}");
        let Some(states) = self.records(Part::States, states, count, at, what)? else { return Ok(()) };
        let Some(initial) = self.records(Part::States, initial, 1, at, what)? else { return Ok(()) };

        for i in 0..count {
            self.state(states + i * self.lists[Part::States as usize].size, name)?;
        }
        self.state(initial, name)
    }

    fn state(&mut self, at: i64, machine: MachineName) -> Result<(), ReadError> {
        if !self.states.insert(at) {
            return Ok(());
        }
        let name = StateName { id: self.value(at)?, machine };
        self.conditions(at, name)?;
        for i in [3, 5, 7] {
            self.commands(at + self.size * i, at, name)?;
        }
        Ok(())
    }

    /// The conditions of a state, with those inside them.
    fn conditions(&mut self, state: i64, name: StateName) -> Result<(), ReadError> {
        let mut open = vec![self.links(None, state + self.size, state, name)?];
        while let Some(links) = open.last_mut() {
            if links.left == 0 {
                if let Some(condition) = links.condition {
                    self.conditions.insert(condition, false);
                }
                open.pop();
                continue;
            }
            let from = links.next;
            links.next = links.next.wrapping_add(self.size);
            links.left -= 1;
            open.extend(self.condition(from, name)?);
        }
        Ok(())
    }

    /// The links that a state or a condition has in this field, or none when they are outside their list.
    fn links(&mut self, condition: Option<i64>, field: i64, from: i64, name: StateName) -> Result<Links, ReadError> {
        let (offset, count) = (self.value(field)?, self.value(field + self.size)?);
        let next = START.wrapping_add(offset);
        let into = next.wrapping_sub(self.links.start);
        if count == 0 {
            return Ok(Links { condition, next, left: 0 });
        }
        if count < 0 || into < 0 || into % self.size != 0 || (into / self.size).wrapping_add(count) > self.links.count {
            self.report.fatal(
                "ESD-Data",
                from,
                format!(
                    "{name} has conditions outside their list in the file. The game doesn't check this and will likely \
                     crash."
                ),
            );
            return Ok(Links { condition, next, left: 0 });
        }
        Ok(Links { condition, next, left: count })
    }

    /// The condition that a link leads to, but not yet those inside it. Gives their links, unless this one was read before.
    fn condition(&mut self, from: i64, name: StateName) -> Result<Option<Links>, ReadError> {
        let offset = self.value(from)?;
        let Some(at) = self.records(Part::Conditions, offset, 1, from, name)? else { return Ok(None) };
        match self.conditions.get(&at) {
            Some(true) => {
                self.report.fatal(
                    "ESD-Loop",
                    at,
                    format!(
                        "{name} has a condition that is inside itself. The game would check it without end, and crash."
                    ),
                );
                return Ok(None);
            }
            Some(false) => return Ok(None),
            None => self.conditions.insert(at, true),
        };

        let target = self.value(at)?;
        if target != -1 {
            self.records(Part::States, target, 1, at, name)?;
        }
        self.commands(at + self.size, at, name)?;
        self.expression(at + self.size * 5, at, format_args!("{name} has a condition"))?;
        self.links(Some(at), at + self.size * 3, at, name).map(Some)
    }

    /// The commands that a state or a condition has in this field.
    fn commands(&mut self, field: i64, from: i64, name: StateName) -> Result<(), ReadError> {
        let (offset, count) = (self.value(field)?, self.value(field + self.size)?);
        let Some(start) = self.records(Part::Commands, offset, count, from, name)? else { return Ok(()) };
        for i in 0..count {
            self.command(start + i * self.lists[Part::Commands as usize].size, name)?;
        }
        Ok(())
    }

    fn command(&mut self, at: i64, name: StateName) -> Result<(), ReadError> {
        let (bank, id) = (self.file.i32(at)?, self.file.i32(at + 4)?);
        let (offset, count) = (self.value(at + 8)?, self.value(at + 8 + self.size)?);
        let command = format_args!("{name} has a command ({bank}:{id})");
        if !(1..=7).contains(&bank) {
            self.report.wrong("ESD-Bank", at, format!("{command} in a bank the game doesn't know. It would skip it."));
            return Ok(());
        }

        // Bank 4 and 5 use their first arguments without a look at the count (ER 14208C690)
        let needed = match bank {
            4 => 2,
            5 => 1,
            _ => 0,
        };
        let most = i64::from(self.report.game.esd_max_arguments);
        if count < needed {
            self.report.fatal(
                "ESD-Arguments",
                at,
                format!(
                    "{command} with {count} arguments, but it needs {needed}. The game doesn't check this and will likely \
                     crash."
                ),
            );
        } else if bank < 6 && count - i64::from(bank == 5) > most {
            self.report.fatal(
                "ESD-Arguments",
                at,
                format!(
                    "{command} with {count} arguments, but the game only has room for {most}. It would write over other \
                     data, and likely crash."
                ),
            );
        }

        if bank == 6 && !self.ids.contains(&id) {
            self.missing_count += 1;
            if self.missing.len() < GameReadReport::MAX_PER_RULE {
                self.missing.push((at, id, name));
            }
        }

        let Some(start) = self.records(Part::Arguments, offset, count, at, command)? else { return Ok(()) };
        for i in 0..count {
            let argument = start + i * self.lists[Part::Arguments as usize].size;
            self.expression(argument, argument, format_args!("{command}, argument {},", i + 1))?;
        }
        Ok(())
    }

    /// Runs the expression that `field` points at without its values, for what it does to the stack. The game goes by the end
    /// mark, not by the length.
    fn expression(&mut self, field: i64, from: i64, what: impl Display) -> Result<(), ReadError> {
        let (offset, length) = (self.value(field)?, self.value(field + self.size)?);
        if offset == -1 || length == 0 {
            self.report.wrong(
                "ESD-Expression",
                from,
                format!("{what} without an expression. The game would use a value left in memory."),
            );
            return Ok(());
        }
        let room = self.end - START;
        if offset < 0 || length < 0 || offset > room || length > room - offset {
            self.report.fatal(
                "ESD-Data",
                from,
                format!(
                    "{what} with an expression outside the file. The game doesn't check this and will likely crash."
                ),
            );
            return Ok(());
        }

        let mut at = START + offset;
        let stop = at + length;
        let (mut depth, mut most, mut too_few) = (0, 0, false);
        loop {
            if at >= stop {
                self.report.fatal(
                    "ESD-Expression",
                    from,
                    format!(
                        "{what} with an expression that has no end mark. The game would go on into the data after it, and \
                         may crash."
                    ),
                );
                return Ok(());
            }
            let op = self.file.u8(at)?;
            at += 1;
            if op == 0xA1 {
                break;
            }
            if op == self.report.game.esd_missing_op {
                self.report.fatal(
                    "ESD-Expression",
                    from,
                    format!(
                        "{what} with an expression that uses 0x{op:02X}, which the game doesn't have. It will crash there."
                    ),
                );
                return Ok(());
            }
            // Works in the game, but what it does to the stack is not known
            let Some((take, give, more)) = self.operation(op, at, stop)? else { return Ok(()) };
            too_few |= depth < take;
            depth = (depth - take).max(0) + give;
            most = most.max(depth);
            at += more;
        }

        if too_few || depth == 0 {
            self.report.wrong(
                "ESD-Expression",
                from,
                format!(
                    "{what} with an expression that uses more values than it has. The game would use what is left in memory."
                ),
            );
        } else if most > STACK_SIZE {
            self.report.fatal(
                "ESD-Expression",
                from,
                format!(
                    "{what} with an expression that holds {most} values at once, but the game has room for {STACK_SIZE}. It \
                     would write over other data, and likely crash."
                ),
            );
        }
        Ok(())
    }

    /// How many values an operation takes from the stack, how many it puts there, and how many bytes after it belong to it.
    fn operation(&self, op: u8, at: i64, stop: i64) -> Result<Option<(i64, i64, i64)>, ReadError> {
        Ok(Some(match op {
            ..0x80 => (0, 1, 0),
            0x80 | 0x82 => (0, 1, 4),
            0x81 => (0, 1, 8),
            0x83 | 0xB8 => (1, 1, 0),
            0x84..=0x8B => (i64::from(op) - 0x83, 1, 0), // A function's ID and 0 to 7 arguments
            0x8C | 0x8E..=0x96 | 0x98 | 0x99 => (2, 1, 0),
            0x8D | 0x9A | 0xB7 | 0xA7..=0xAE => (1, 1, 0),
            0xA2 | 0xA6 => (0, 0, 0),
            0xAF..=0xB6 | 0xB9 | 0xBA => (0, 1, 0),
            0xA5 => (0, 1, self.text(at, stop)?),
            _ => return Ok(None),
        }))
    }

    /// The length of a UTF-16 string with its terminator, or up to `stop` if it has none.
    fn text(&self, at: i64, stop: i64) -> Result<i64, ReadError> {
        let mut end = at;
        while end + 1 < stop {
            if self.file.u16(end)? == 0 {
                return Ok(end - at + 2);
            }
            end += 2;
        }
        Ok(stop - at)
    }
}
