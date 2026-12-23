use std::collections::HashSet;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// What a game's readers of navigation files take.
#[derive(Debug, Clone, Copy)]
pub struct NavRules {
    /// Oldest and newest version of an NVA
    pub versions: (u32, u32),
    pub navmesh_versions: &'static [u32],
    pub gate_versions: &'static [u32],
    /// The first section type of an NVA at which the game stops reading
    pub section_types: u32,
    /// Whether the sections must come in the order of their types
    pub fixed_order: bool,
    /// Whether version 4 navmeshes take 0x60 bytes, with their list of connected ones elsewhere
    pub compact_navmeshes: bool,
    /// Whether a navmesh may have more than 16 gates (SDT 14102A747 grows its list)
    pub any_gates: bool,
    /// Whether connections between maps have their own files (NVC)
    pub map_connections: bool,
    /// Whether there are files for flying (NVVA, NVVE)
    pub flying: bool,
    /// Whether the IDs in a .nvmhktbnd are known to say what a file is
    pub binder_ids: bool,
    /// The version of the .ngp files of Dark Souls II, 0 in other games
    pub graph: u32,
}

impl NavRules {
    pub(crate) const DEFAULT: Self = Self {
        versions: (0, 0),
        navmesh_versions: &[],
        gate_versions: &[1],
        section_types: SECTION_TYPES as u32,
        fixed_order: false,
        compact_navmeshes: false,
        any_gates: false,
        map_connections: false,
        flying: false,
        binder_ids: false,
        graph: 0,
    };
}

/// More than any game knows.
const SECTION_TYPES: usize = 14;

const NAVMESHES: u32 = 0;
const FACE_DATA: u32 = 1;
const CONNECTORS: u32 = 4;
const EDGES: u32 = 5;
const NODES: u32 = 6;
const GATES: u32 = 8;

/// Places for gates in a navmesh, ER 140C2D0F1: 16 of 0x70 bytes, filled without a check of the number.
const MAX_GATES: u32 = 16;

/// The navigation files with sections: NVA (the navmeshes of a map), NVC (connections between maps) and AC6's NVVA and NVVE
/// (flying). The games copy the file and keep a pointer to each section. A section with a version they don't know is skipped
/// without a word.
///
/// - NVA: ER 140C8D940, NR 140DC6780, AC6 1414DBD90, SDT 1410AE8E0, DS3 140E1EBF0
/// - NVC: ER 140C90D80, NR 140DCA380, AC6 1414DD8C0
/// - NVVA: AC6 1414D7580
/// - NVVE: AC6 1414DAA30
/// - Gates: ER 140C2F000
/// - Connectors: ER 140C8DCC0, 140C8DEC0
pub(crate) struct NavmeshGameReader;

impl GameFileReader for NavmeshGameReader {
    fn name(&self) -> &'static str {
        "NavmeshGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(Kind::of(name).is_some())
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let (Some(own), Some(kind)) = (&report.game.nav, Kind::of(name)) else { return Ok(()) };
        let Some(((oldest, newest), types)) = kind.accepted(own) else { return Ok(()) };
        let rules = kind.rules();

        if !file.has(0, 0x10) || !file.starts_with(rules.magic) {
            report.fatal(
                rules.format,
                0,
                format!(
                    "This is not a {} file. The game ignores it, so the map would have no navigation from it.",
                    rules.kind
                ),
            );
            return Ok(());
        }
        let version = file.u32(4)?;
        if version < oldest || version > newest {
            report.fatal(
                rules.version,
                4,
                format!(
                    "The file has version {version}, which this game doesn't take. It would ignore the file, and enemies \
                     would not find their way."
                ),
            );
            return Ok(());
        }

        let sections = if own.fixed_order && kind == Kind::Nva {
            sections_in_order(file, report, own, version)?
        } else {
            sections_by_type(file, report, own, kind, types)?
        };
        let Some(sections) = sections else { return Ok(()) };
        if kind == Kind::Nvve {
            return Ok(());
        }
        if kind != Kind::Nvc {
            check_navmeshes(file, report, own, &sections, kind, version)?;
        }
        check_connections(file, report, &sections, kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Nva,
    Nvc,
    Nvva,
    Nvve,
}

/// A kind's name and magic, and what its rules are called.
struct KindRules {
    kind: &'static str,
    magic: &'static [u8],
    format: &'static str,
    version: &'static str,
    data: &'static str,
    section: &'static str,
    name: &'static str,
    connector: &'static str,
}

macro_rules! kind_rules {
    ($kind:literal, $magic:literal) => {
        &KindRules {
            kind: $kind,
            magic: $magic,
            format: concat!($kind, "-Format"),
            version: concat!($kind, "-Version"),
            data: concat!($kind, "-Data"),
            section: concat!($kind, "-Section"),
            name: concat!($kind, "-Name"),
            connector: concat!($kind, "-Connector"),
        }
    };
}

impl Kind {
    fn of(name: &str) -> Option<Self> {
        const ENDS: [(&str, Kind); 4] =
            [(".nva", Kind::Nva), (".nvc", Kind::Nvc), (".nvva", Kind::Nvva), (".nvve", Kind::Nvve)];
        ENDS.iter().find(|(end, _)| without_end(name, end).is_some()).map(|(_, kind)| *kind)
    }

    fn rules(self) -> &'static KindRules {
        match self {
            Self::Nva => kind_rules!("NVA", b"NVMA"),
            Self::Nvc => kind_rules!("NVC", b"NVMC"),
            Self::Nvva => kind_rules!("NVVA", b"NVVA"),
            Self::Nvve => kind_rules!("NVVE", b"NVVE"),
        }
    }

    /// The oldest and newest version taken, and the first section type not known. `None` when the game has no such files.
    fn accepted(self, own: &NavRules) -> Option<((u32, u32), u32)> {
        match self {
            Self::Nva => Some((own.versions, own.section_types)),
            Self::Nvc if own.map_connections => Some(((1, 3), 5)),
            Self::Nvva if own.flying => Some(((1, 1), 12)),
            Self::Nvve if own.flying => Some(((2, 2), 2)),
            _ => None,
        }
    }

    fn section_versions(self, section: u32, own: &NavRules) -> &'static [u32] {
        match (self, section) {
            (Self::Nva, NAVMESHES) => own.navmesh_versions,
            (Self::Nva, GATES) => own.gate_versions,
            (Self::Nvva, NAVMESHES) => &[3],
            (Self::Nvve, 0) => &[2],
            _ => &[1],
        }
    }

    /// The size of one record of a section, or 0 when it isn't known.
    fn record_size(self, section: u32, version: u32, own: &NavRules) -> i64 {
        match (self, section) {
            (Self::Nvve, 0 | 1) | (Self::Nvc, 1 | 3) => 0x10,
            (Self::Nvc, 0) => 0x20,
            (Self::Nvc, 2) => 8,
            (Self::Nvc | Self::Nvve, _) => 0,
            (_, NAVMESHES) if own.compact_navmeshes && version == 4 => 0x60,
            (_, NAVMESHES) => 0x90,
            (_, FACE_DATA | NODES) => 8,
            (_, 2) => 0x210,
            (_, 3) => 0x80,
            (_, CONNECTORS | 7) => 0x20,
            (_, EDGES | 11) => 0x10,
            (_, GATES) if version == 2 => 0x20,
            (_, GATES) => 0x30,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Section {
    at: i64,
    count: i64,
    version: u32,
}

/// By their type. One that isn't there has no records.
type Sections = [Section; SECTION_TYPES];

/// Whether the section fits. Neither its length nor its count is checked by the games.
fn fits(file: GameFile, report: &mut GameReadReport, kind: Kind, header: i64, needed: i64) -> Result<bool, ReadError> {
    let length = i64::from(file.u32(header + 8)?);
    if file.has(header + 0x10, length) && needed <= length {
        return Ok(true);
    }
    report.fatal(
        kind.rules().data,
        header,
        format!(
            "Section {} says it has {} records in {length} bytes, which don't fit. The game doesn't check this and will \
             likely crash.",
            file.u32(header)?,
            file.u32(header + 0xC)?
        ),
    );
    Ok(false)
}

fn sections_by_type(
    file: GameFile,
    report: &mut GameReadReport,
    own: &NavRules,
    kind: Kind,
    types: u32,
) -> Result<Option<Sections>, ReadError> {
    let rules = kind.rules();
    let mut sections = Sections::default();
    let mut at = 0x10;
    let mut stopped = false;

    for left in (1..=file.u32(0xC)?).rev() {
        if !file.has(at, 0x10) {
            report.fatal(
                rules.data,
                0xC,
                format!(
                    "The file should have {left} more sections, but it ends. The game doesn't check this and will likely \
                     crash."
                ),
            );
            return Ok(None);
        }

        let (section, version, count) = (file.u32(at)?, file.u32(at + 4)?, file.u32(at + 0xC)?);
        let size = kind.record_size(section, version, own);
        let known = section < types && kind.section_versions(section, own).contains(&version);
        if !fits(file, report, kind, at, if known { i64::from(count) * size } else { 0 })? {
            return Ok(None);
        }

        if stopped {
            if section < types && count > 0 && size > 0 {
                report.wrong(
                    rules.section,
                    at,
                    format!(
                        "Section {section} comes after one of a kind this game doesn't know. The game stops reading there, \
                         so this section is lost."
                    ),
                );
            }
        } else if section >= types {
            stopped = true;
        } else if known {
            sections[section as usize] = Section { at: at + 0x10, count: count.into(), version };
        } else if count > 0 {
            report.wrong(
                rules.section,
                at + 4,
                format!(
                    "Section {section} has version {version}, which this game doesn't know. The game skips the section \
                     with its {count} records."
                ),
            );
        }
        at += 0x10 + i64::from(file.u32(at + 8)?);
    }
    Ok(Some(sections))
}

/// SDT and DS3 expect section 0, then 1, and so on. They don't look at the number of sections.
fn sections_in_order(
    file: GameFile,
    report: &mut GameReadReport,
    own: &NavRules,
    version: u32,
) -> Result<Option<Sections>, ReadError> {
    let mut sections = Sections::default();
    let mut at = 0x10;

    for section in 0..if version < 4 { 8 } else { 9 } {
        if !file.has(at, 0x10) {
            report.fatal(
                "NVA-Data",
                at,
                format!(
                    "The file ends where section {section} should be. The game doesn't check this and will likely crash."
                ),
            );
            return Ok(None);
        }

        let (present, version) = (file.u32(at)?, file.u32(at + 4)?);
        if present != section || !Kind::Nva.section_versions(section, own).contains(&version) {
            // The step to the next section is then 0x10 bytes short, which only ends well at the last one
            report.fatal(
                "NVA-Section",
                at,
                format!(
                    "The game expects section {section} here, but finds section {present} of version {version}. It would \
                     read the rest of the file wrong."
                ),
            );
            return Ok(None);
        }

        let count = i64::from(file.u32(at + 0xC)?);
        if !fits(file, report, Kind::Nva, at, count * Kind::Nva.record_size(section, version, own))? {
            return Ok(None);
        }
        sections[section as usize] = Section { at: at + 0x10, count, version };
        at += 0x10 + i64::from(file.u32(at + 8)?);
    }
    Ok(Some(sections))
}

/// The navmeshes, and in an NVA their gates and whose the connectors are.
fn check_navmeshes(
    file: GameFile,
    report: &mut GameReadReport,
    own: &NavRules,
    sections: &Sections,
    kind: Kind,
    version: u32,
) -> Result<(), ReadError> {
    let rules = kind.rules();
    let navmeshes = sections[NAVMESHES as usize];
    let gates = sections[GATES as usize];
    let size = kind.record_size(NAVMESHES, navmeshes.version, own);
    let mut names = HashSet::new();

    for i in 0..navmeshes.count {
        let at = navmeshes.at + i * size;
        let name = file.u32(at + 0x30)?;

        // ER 140C8D830 walks through all of them and takes the first
        if !names.insert(name) {
            report.notice(
                rules.name,
                at + 0x30,
                format!("Two navmeshes have the name ID {name}. The game only finds the first by that ID."),
            );
        }

        // SDT 1410AE990
        if size == 0x60 {
            let connected = i64::from(file.u32(at + 0x44)?);
            if connected > 0 && !file.has(file.u32(at + 0x50)?.into(), connected * 4) {
                report.fatal(
                    rules.data,
                    at + 0x50,
                    format!(
                        "The list of navmeshes connected to {name} is not in the file. The game doesn't check this and \
                         will likely crash."
                    ),
                );
            }
        }

        // ER 140C2F019. Earlier versions work the gates out in another way
        if kind != Kind::Nva || version < 4 {
            continue;
        }
        let (first, count) = (u32::from(file.u16(at + 0x48)?), u32::from(file.u16(at + 0x4A)?));
        if count > MAX_GATES && !own.any_gates {
            report.fatal(
                "NVA-Gates",
                at + 0x4A,
                format!(
                    "Navmesh {name} has {count} gates, but the game only has room for {MAX_GATES}. The rest would \
                     overwrite other memory, and the game will likely crash."
                ),
            );
        }
        if count > 0 && i64::from(first + count) > gates.count {
            report.wrong(
                "NVA-Gates",
                at + 0x48,
                format!(
                    "Navmesh {name} uses gates {first} to {}, but the file has {}. Enemies would not find a way through \
                     the missing ones.",
                    first + count - 1,
                    gates.count
                ),
            );
        }
    }

    if kind != Kind::Nva {
        return Ok(());
    }
    check_gates(file, report, own, gates, navmeshes.count)?;

    let connectors = sections[CONNECTORS as usize];
    for i in 0..connectors.count {
        let at = connectors.at + i * 0x20;
        let name = file.u32(at)?;
        if !names.contains(&name) {
            report.wrong(
                "NVA-Connector",
                at,
                format!(
                    "Connector {i} belongs to navmesh {name}, which is not in the file. The game skips it, so enemies \
                     would not cross there."
                ),
            );
        }
    }
    Ok(())
}

fn check_gates(
    file: GameFile,
    report: &mut GameReadReport,
    own: &NavRules,
    gates: Section,
    navmeshes: i64,
) -> Result<(), ReadError> {
    let size = Kind::Nva.record_size(GATES, gates.version, own);
    for i in 0..gates.count {
        let at = gates.at + i * size;
        let target = file.i16(at + 0xC)?;
        if i64::from(target) >= navmeshes {
            report.wrong(
                "NVA-Gates",
                at + 0xC,
                format!("Gate {i} leads to navmesh {target}, but the file has {navmeshes}. Enemies would not use it."),
            );
        }

        if gates.version == 2 {
            let costs = i64::from(file.u32(at + 0x10)?);
            if costs > 0 && !file.has(file.u32(at + 0x18)?.into(), costs * 2) {
                report.fatal(
                    "NVA-Data",
                    at + 0x18,
                    format!(
                        "The {costs} costs of gate {i} are not in the file. The game doesn't check this and will likely \
                         crash."
                    ),
                );
            }
        }
    }
    Ok(())
}

/// ER 140C8E013 only checks that the first connection exists, then copies all of them.
fn check_connections(
    file: GameFile,
    report: &mut GameReadReport,
    sections: &Sections,
    kind: Kind,
) -> Result<(), ReadError> {
    let rule = kind.rules().connector;
    // NVC has the same three sections under 0 to 2
    let first = if kind == Kind::Nvc { 0 } else { CONNECTORS as usize };
    let connectors = sections[first];

    for i in 0..connectors.count {
        let at = connectors.at + i * 0x20;
        let edges = ("edges", sections[first + 1].count, file.u32(at + 8)?, file.u32(at + 0x10)?);
        let nodes = ("graph nodes", sections[first + 2].count, file.u32(at + 0xC)?, file.u32(at + 0x18)?);
        for (what, all, count, start) in [edges, nodes] {
            if count == 0 || i64::from(start) + i64::from(count) <= all {
                continue;
            }
            let message = format!("Connector {i} uses {count} {what} from {start} on, but the file has {all}.");
            if i64::from(start) < all {
                report.fatal(rule, at, message + " The game would read past them and likely crash.");
            } else {
                report.wrong(rule, at, message + " The game skips them, so enemies would not cross there.");
            }
        }
    }
    Ok(())
}

/// ER 140BF08B8, NR 140D30E01: the ID of a file says which navmeshes it has. Others are not registered.
pub(crate) fn is_binder_id(id: u32) -> bool {
    matches!(id, 10000..30000 | 40000..44000)
}
