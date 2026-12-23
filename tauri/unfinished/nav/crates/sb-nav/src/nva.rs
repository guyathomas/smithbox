use crate::util::{count, file_enum, get_i32s, len16, len32, part, pos32, read_list, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Vector4, Writer};
use serde::{Deserialize, Serialize};

/// Where the navmeshes of a map are, and how they connect, from BB and DS3 to the Duskbloods. Extension: .nva
///
/// Also the volumes AC6's flying enemies move in. Extension: .nvva
///
/// A section the file doesn't have is `None`. The version decides which can be written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nva {
    pub version: NvaVersion,
    pub navmeshes: Option<Section<Navmesh>>,
    pub face_datas: Option<Section<FaceData>>,
    pub node_banks: Option<Section<NodeBank>>,
    /// Empty before ER.
    pub entries3: Option<Section<Entry3>>,
    pub connectors: Option<Section<Connector>>,
    pub level_connectors: Option<Section<LevelConnector>>,
    pub entries9: Option<Section<Entry9>>,
    pub entries10: Option<Section<Entry10>>,
    pub entries11: Option<Section<Entry11>>,
    pub entries13: Option<Section<Entry13>>,
    /// Only in NR.
    pub entries14: Option<Section<Entry14>>,
    /// Section 11 of the Duskbloods, whose sections 11 to 13 are lists of points unlike those of other games. The
    /// header of each has [`POINT_LIST_HEADER`] values.
    pub point_lists11: Option<Section<PointList>>,
    /// Section 12 of the Duskbloods, with headers of [`POINT_LIST_HEADER`] values.
    pub point_lists12: Option<Section<PointList>>,
    /// Section 13 of the Duskbloods, with headers of [`POINT_LIST_HEADER_13`] values.
    pub point_lists13: Option<Section<PointList>>,
    /// Whether there is a section 12, which is always empty.
    pub has_section12: bool,
    pub section12_version: i32,
}

file_enum! {
    NvaVersion: u32 {
        /// The nav volumes of AC6 (.nvva), which are like its navmeshes but have another magic.
        ArmoredCore6NavVolume = 1,
        /// A single test map of BB, m29_03_10_00. Has no gate nodes.
        OldBloodborne = 3,
        /// Also Bloodborne.
        DarkSouls3 = 4,
        Sekiro = 5,
        /// Like ER without sections 12 and 13.
        ArmoredCore6 = 7,
        /// Also Nightreign.
        EldenRing = 8,
        /// Of the network test.
        Duskbloods = 19,
    }
}

/// A list of one type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section<T> {
    /// The format of the entries. Only navmeshes have more than one: 2 in DS3 and the BB test map, 3 in BB and AC6, and
    /// 4 in the others.
    pub version: i32,
    pub entries: Vec<T>,
}

impl<T> Section<T> {
    pub fn new(version: i32) -> Self {
        Self { version, entries: Vec::new() }
    }
}

impl<T> Default for Section<T> {
    fn default() -> Self {
        Self::new(1)
    }
}

/// A navmesh placed in the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Navmesh {
    pub position: Vector3,
    pub position_w: f32,
    /// In radians.
    pub rotation: Vector3,
    pub rotation_w: f32,
    pub scale: Vector3,
    pub scale_w: f32,
    pub name_id: i32,
    pub model_id: i32,
    pub face_data_index: i32,
    pub unk3c: i32,
    /// Should be the number of vertices in the model.
    pub face_count: i32,
    pub unk4c: i32,
    /// Usually 2.4, sometimes 2. Only in ER, NR and AC6.
    pub unk44: f32,
    /// Usually 0xFF01. Only in ER, NR and AC6.
    pub unk50: i32,
    /// Only from Sekiro on, like the two after it. 0 in navmeshes, -1 in nav volumes.
    pub unk54: i32,
    pub unk58: i32,
    pub unk5c: i32,
    /// The name IDs of connected navmeshes; at most 16 before Sekiro. In ER, NR and AC6 it is 12 values that are all 0
    /// in retail files.
    pub connected_navmeshes: Vec<i32>,
    /// Nodes of the graph between navmeshes.
    pub gate_nodes: Vec<GateNode>,
    /// The index of the first gate node in the file, if it had one without having any gate nodes. It should be where
    /// the next one would go, but some files of DS3, BB and Sekiro have others. Used again while there are no nodes.
    pub empty_gate_node_index: Option<i16>,
}

impl Default for Navmesh {
    fn default() -> Self {
        Self {
            position: Vector3::default(),
            position_w: 0.0,
            rotation: Vector3::default(),
            rotation_w: 0.0,
            scale: Vector3::new(1.0, 1.0, 1.0),
            scale_w: 1.0,
            name_id: 0,
            model_id: 0,
            face_data_index: 0,
            unk3c: 0,
            face_count: 0,
            unk4c: 0,
            unk44: 2.4,
            unk50: 0xFF01,
            unk54: 0,
            unk58: 0,
            unk5c: 0,
            connected_navmeshes: Vec::new(),
            gate_nodes: Vec::new(),
            empty_gate_node_index: None,
        }
    }
}

/// A node of the graph between navmeshes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GateNode {
    pub position: Vector3,
    pub connected_navmesh_index: i16,
    pub node_sub_id: i16,
    /// The distances to other gate nodes, or -1. Exactly 16 when read in all games but Sekiro and the Duskbloods, and
    /// no more than that can be written.
    pub neighbour_gate_node_costs: Vec<i16>,
    /// Only in Sekiro and the Duskbloods.
    pub unk14: i32,
    /// Only in the Duskbloods, where it looks like a leftover pointer.
    pub unk18: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceData {
    pub unk00: i32,
    pub unk04: i32,
}

/// A group of faces that events can change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeBank {
    pub bank_id: i32,
    /// At most 64.
    pub faces: Vec<NodeBankFace>,
    /// In ER, the entity ID by which EMEVD 2003[13] adds or removes flags of the faces. 0 if no event uses the bank.
    pub entity_id: i32,
    pub unk0c: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeBankFace {
    pub face_index: i32,
    /// In ER, the name ID of the navmesh the face is in.
    pub collision_id: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry3 {
    pub vectors: [Vector4; 8],
}

/// A connection between two navmeshes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connector {
    /// The name ID of the first navmesh; in an NVC, that of the first map.
    pub main_name_id: i32,
    /// The name ID of the second navmesh; in an NVC, that of the second map.
    pub target_name_id: i32,
    pub unk14: i32,
    pub unk1c: i32,
    pub nav_mesh_connections: Vec<NavMeshConnection>,
    pub graph_connections: Vec<GraphConnection>,
}

/// The edges of two faces that meet, the opposite one being in the second navmesh.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavMeshConnection {
    pub face_index: i32,
    pub edge_index: i32,
    pub opposite_face_index: i32,
    pub opposite_edge_index: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphConnection {
    pub node_index: i32,
    pub opposite_node_index: i32,
}

/// Believed to have something to do with connecting maps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelConnector {
    pub position: Vector3,
    pub position_w: f32,
    pub navmesh_id: i32,
    pub unk14: i32,
    pub unk18: i32,
    pub unk1c: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry9 {
    pub unk00: i32,
    pub unk04: i32,
    pub unk08: i32,
    pub unk0c: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry10 {
    pub unk00: Vector4,
    pub unk10: i32,
    pub unk14: i32,
    pub unk18: i32,
    pub unk1c: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry11 {
    /// In ER, the UID by which NVC files name the map.
    pub unk00: i32,
    pub unk04: i32,
    pub unk08: i32,
    pub unk0c: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry13 {
    pub vectors: [Vector4; 6],
    pub ints: [i32; 8],
}

/// A point placed in the map.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry14 {
    pub position: Vector3,
    /// Presumably the Y rotation, in radians.
    pub unk0c: f32,
    /// About 0.05 to 0.52, and nearly the same within a file.
    pub unk10: f32,
    /// Always less than the number of entries, but not always the index of this one.
    pub unk14: i32,
    pub unk18: i32,
    pub unk1c: i32,
}

/// A list of points in the Duskbloods, of unknown use.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PointList {
    /// The header's values in order, without the number of points and their offset.
    pub header: Vec<i32>,
    /// Look like a position, and a value that is often 1 or -1.
    pub points: Vec<Vector4>,
}

/// The length of the headers in sections 11 and 12. The number of points is stored after the first 3.
pub const POINT_LIST_HEADER: usize = 5;
/// The length of the headers in section 13. The number of points is stored after the first 4.
pub const POINT_LIST_HEADER_13: usize = 9;

/// The sections in the order of the files. 5, 6 and 8 have the lists of the connectors and navmeshes.
const SECTION_ORDER: [i32; 15] = [11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 14, 12, 13];
const DUSKBLOODS_ORDER: [i32; 15] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

const MAX_CONNECTED_NAVMESHES: usize = 16;
const ELDEN_RING_CONNECTED_NAVMESHES: usize = 12;
const MAX_NODE_BANK_FACES: usize = 64;
const MAX_GATE_NODE_COSTS: usize = 16;

impl Default for Nva {
    /// An empty file for ER.
    fn default() -> Self {
        Self {
            version: NvaVersion::EldenRing,
            navmeshes: Some(Section::new(4)),
            face_datas: Some(Section::default()),
            node_banks: Some(Section::default()),
            entries3: Some(Section::default()),
            connectors: Some(Section::default()),
            level_connectors: Some(Section::default()),
            entries9: Some(Section::default()),
            entries10: Some(Section::default()),
            entries11: Some(Section::default()),
            entries13: Some(Section::default()),
            has_section12: true,
            ..Self::without_sections(NvaVersion::EldenRing)
        }
    }
}

impl SoulsFile for Nva {
    fn matches(br: &mut Reader) -> Result<bool> {
        let magic = br.get_ascii_len(0, 4)?;
        Ok(magic == "NVMA" || magic == "NVVA")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["NVMA", "NVVA"])?;
        let version = NvaVersion::try_from(br.read_u32()?)?;
        br.read_u32()?; // File size
        let section_count = count(br.read_i32()?)?;

        let budget = &mut Budget::new(br);
        let mut nva = Self::without_sections(version);
        let mut gate_node_ranges = Vec::new();
        let mut connectors = None;
        let mut nav_mesh_connections = None;
        let mut graph_connections = None;
        let mut gate_nodes = None;
        for _ in 0..section_count {
            budget.take(1, 0x10)?;
            let index = br.get_i32(br.position())?;
            match index {
                0 => {
                    let section = read_section(br, budget, index, &[2, 3, 4], |br, budget, section_version| {
                        Navmesh::read(br, budget, NavmeshLayout::new(version, section_version))
                    })?;
                    let (entries, ranges) = section.entries.into_iter().unzip();
                    nva.navmeshes = Some(Section { version: section.version, entries });
                    gate_node_ranges = ranges;
                }
                1 => nva.face_datas = Some(read_entries(br, budget, index, FaceData::read)?),
                2 => nva.node_banks = Some(read_entries(br, budget, index, NodeBank::read)?),
                3 => nva.entries3 = Some(read_entries(br, budget, index, Entry3::read)?),
                4 => connectors = Some(read_entries(br, budget, index, RawConnector::read)?),
                5 => nav_mesh_connections = Some(read_entries(br, budget, index, NavMeshConnection::read)?.entries),
                6 => graph_connections = Some(read_entries(br, budget, index, GraphConnection::read)?.entries),
                7 => nva.level_connectors = Some(read_entries(br, budget, index, LevelConnector::read)?),
                8 => {
                    let wide = version == NvaVersion::Duskbloods;
                    let section = read_section(br, budget, index, &[1, 2], |br, budget, section_version| {
                        GateNode::read(br, budget, section_version, wide)
                    })?;
                    gate_nodes = Some(section.entries);
                }
                9 => nva.entries9 = Some(read_entries(br, budget, index, Entry9::read)?),
                10 => nva.entries10 = Some(read_entries(br, budget, index, Entry10::read)?),
                11 if version == NvaVersion::Duskbloods => {
                    nva.point_lists11 = Some(read_point_lists(br, budget, index)?)
                }
                12 if version == NvaVersion::Duskbloods => {
                    nva.point_lists12 = Some(read_point_lists(br, budget, index)?)
                }
                13 if version == NvaVersion::Duskbloods => {
                    nva.point_lists13 = Some(read_point_lists(br, budget, index)?)
                }
                11 => nva.entries11 = Some(read_entries(br, budget, index, Entry11::read)?),
                12 => {
                    br.read_i32()?;
                    nva.section12_version = br.read_i32()?;
                    let length = br.read_i32()?;
                    br.read_i32()?; // Count
                    br.skip(length.into());
                    nva.has_section12 = true;
                }
                13 => nva.entries13 = Some(read_entries(br, budget, index, Entry13::read)?),
                14 => nva.entries14 = Some(read_entries(br, budget, index, Entry14::read)?),
                _ => return Err(Error::invalid_data(format!("Unrecognized section index: {index}"))),
            }
        }

        if let Some(navmeshes) = &mut nva.navmeshes {
            for (navmesh, (start, length)) in navmeshes.entries.iter_mut().zip(gate_node_ranges) {
                let mut length = length;
                match &gate_nodes {
                    Some(gate_nodes) => {
                        let nodes = part(gate_nodes, start.into(), length.into(), "gate nodes")?;
                        for node in nodes {
                            budget.take(1, 0x20)?;
                            budget.take(node.neighbour_gate_node_costs.len(), 2)?;
                        }
                        navmesh.gate_nodes = nodes.to_vec();
                    }
                    None => length = 0,
                }
                if length == 0 {
                    navmesh.empty_gate_node_index = Some(start);
                }
            }
        }

        if let Some(connectors) = connectors {
            let nav_mesh_connections = nav_mesh_connections.unwrap_or_default();
            let graph_connections = graph_connections.unwrap_or_default();
            let entries = connectors
                .entries
                .into_iter()
                .map(|raw| raw.take_connections(budget, &nav_mesh_connections, &graph_connections))
                .collect::<Result<_>>()?;
            nva.connectors = Some(Section { version: connectors.version, entries });
        }
        Ok(nva)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        // Only the version decides the magic, also when the file that was read had the other one
        bw.write_ascii(if self.version == NvaVersion::ArmoredCore6NavVolume { "NVVA" } else { "NVMA" }, false);
        bw.write_u32(self.version as u32);
        bw.reserve_i32("FileSize")?;
        bw.reserve_i32("SectionCount")?;

        let duskbloods = self.version == NvaVersion::Duskbloods;
        let mut section_count = 0;
        for index in if duskbloods { DUSKBLOODS_ORDER } else { SECTION_ORDER } {
            section_count += i32::from(self.write_section(bw, index)?);
        }
        bw.fill_i32("SectionCount", section_count)?;
        let size = pos32(bw)?;
        bw.fill_i32("FileSize", size)
    }
}

impl Nva {
    /// A file of a version without any sections.
    pub fn without_sections(version: NvaVersion) -> Self {
        Self {
            version,
            navmeshes: None,
            face_datas: None,
            node_banks: None,
            entries3: None,
            connectors: None,
            level_connectors: None,
            entries9: None,
            entries10: None,
            entries11: None,
            entries13: None,
            entries14: None,
            point_lists11: None,
            point_lists12: None,
            point_lists13: None,
            has_section12: false,
            section12_version: 1,
        }
    }

    /// Writes the section if the file has it, and returns whether it does.
    fn write_section(&self, bw: &mut Writer, index: i32) -> Result<bool> {
        let duskbloods = self.version == NvaVersion::Duskbloods;
        match index {
            0 => {
                write_optional(bw, index, &self.navmeshes, |bw, navmeshes| write_navmeshes(bw, navmeshes, self.version))
            }
            1 => write_entries(bw, index, &self.face_datas, FaceData::write),
            2 => write_optional(bw, index, &self.node_banks, |bw, node_banks| {
                node_banks.entries.iter().try_for_each(|bank| bank.write(bw))
            }),
            3 => write_entries(bw, index, &self.entries3, Entry3::write),
            4 => {
                write_optional(bw, index, &self.connectors, |bw, connectors| write_connectors(bw, &connectors.entries))
            }
            5 => {
                let Some(connectors) = &self.connectors else { return Ok(false) };
                let entries = connectors.entries.iter().flat_map(|c| &c.nav_mesh_connections).cloned().collect();
                write_entries(bw, index, &Some(Section { version: 1, entries }), NavMeshConnection::write)
            }
            6 => {
                let Some(connectors) = &self.connectors else { return Ok(false) };
                let entries = connectors.entries.iter().flat_map(|c| &c.graph_connections).cloned().collect();
                write_entries(bw, index, &Some(Section { version: 1, entries }), GraphConnection::write)
            }
            7 => write_entries(bw, index, &self.level_connectors, LevelConnector::write),
            // Also written if the file that was read had navmeshes but no gate nodes
            8 if self.version != NvaVersion::OldBloodborne => {
                let Some(navmeshes) = &self.navmeshes else { return Ok(false) };
                let entries = navmeshes.entries.iter().flat_map(|navmesh| &navmesh.gate_nodes).collect();
                // Whatever version the section had in the file
                let version = if self.version == NvaVersion::Sekiro || duskbloods { 2 } else { 1 };
                write_optional(bw, index, &Some(Section { version, entries }), |bw, gate_nodes| {
                    write_gate_nodes(bw, &gate_nodes.entries, version, duskbloods)
                })
            }
            9 => write_entries(bw, index, &self.entries9, Entry9::write),
            10 => write_entries(bw, index, &self.entries10, Entry10::write),
            11 if duskbloods => write_point_lists(bw, index, &self.point_lists11),
            12 if duskbloods => write_point_lists(bw, index, &self.point_lists12),
            13 if duskbloods => write_point_lists(bw, index, &self.point_lists13),
            11 => write_entries(bw, index, &self.entries11, Entry11::write),
            12 if self.has_section12 => {
                let section = Section::<()>::new(self.section12_version);
                write_optional(bw, index, &Some(section), |_, _| Ok(()))
            }
            13 => write_entries(bw, index, &self.entries13, Entry13::write),
            14 => write_entries(bw, index, &self.entries14, Entry14::write),
            _ => Ok(false),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------- Sections

fn read_section<T>(
    br: &mut Reader,
    budget: &mut Budget,
    index: i32,
    versions: &[i32],
    mut read: impl FnMut(&mut Reader, &mut Budget, i32) -> Result<T>,
) -> Result<Section<T>> {
    br.assert_i32(&[index])?;
    let version = br.assert_i32(versions)?;
    let length = br.read_i32()?;
    let entry_count = count(br.read_i32()?)?;

    let start = br.position();
    let entries = read_list(entry_count, || {
        // Sections can overlap if their lengths are wrong
        let entry_start = br.position();
        let entry = read(br, budget, version)?;
        budget.take((br.position() - entry_start) as usize, 1)?;
        Ok(entry)
    })?;
    br.set_position(start + i64::from(length));
    Ok(Section { version, entries })
}

/// Reads a section that has only one version, and entries that don't depend on anything else.
fn read_entries<T>(
    br: &mut Reader,
    budget: &mut Budget,
    index: i32,
    read: impl Fn(&mut Reader) -> Result<T>,
) -> Result<Section<T>> {
    read_section(br, budget, index, &[1], |br, _, _| read(br))
}

fn write_optional<T>(
    bw: &mut Writer,
    index: i32,
    section: &Option<Section<T>>,
    write: impl FnOnce(&mut Writer, &Section<T>) -> Result<()>,
) -> Result<bool> {
    let Some(section) = section else { return Ok(false) };
    bw.write_i32s(&[index, section.version]);
    bw.reserve_i32("SectionLength")?;
    bw.write_i32(len32(&section.entries)?);

    let start = pos32(bw)?;
    write(bw, section)?;
    if bw.position() % 0x10 != 0 {
        bw.write_pattern((0x10 - bw.position() % 0x10) as usize, 0xFF);
    }
    let length = pos32(bw)? - start;
    bw.fill_i32("SectionLength", length)?;
    Ok(true)
}

fn write_entries<T>(
    bw: &mut Writer,
    index: i32,
    section: &Option<Section<T>>,
    write: impl Fn(&T, &mut Writer),
) -> Result<bool> {
    write_optional(bw, index, section, |bw, section| {
        section.entries.iter().for_each(|entry| write(entry, bw));
        Ok(())
    })
}

// --------------------------------------------------------------------------------------------------------- Navmeshes

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavmeshLayout {
    /// Connected navmeshes in a block of 16.
    Old,
    /// Connected navmeshes stored after the entries, in the order of the entries.
    Compact,
    /// Has a block of 12 values.
    EldenRing,
}

impl NavmeshLayout {
    fn new(file_version: NvaVersion, section_version: i32) -> Self {
        match (file_version, section_version) {
            // AC6 has the entries of version 4, but gives them version 3
            (NvaVersion::ArmoredCore6 | NvaVersion::ArmoredCore6NavVolume, _) => Self::EldenRing,
            (NvaVersion::Sekiro | NvaVersion::Duskbloods, _) => Self::Compact,
            // Only without asserts: SoulsFormats marks this layout with the number, and so also takes it from a file
            (_, 19) => Self::Compact,
            (_, ..=3) => Self::Old,
            _ => Self::EldenRing,
        }
    }
}

/// The index of the first gate node, and their count.
type GateNodeRange = (i16, i16);

impl Navmesh {
    fn read(br: &mut Reader, budget: &mut Budget, layout: NavmeshLayout) -> Result<(Self, GateNodeRange)> {
        let mut navmesh = Self {
            position: br.read_vector3()?,
            position_w: br.read_f32()?,
            rotation: br.read_vector3()?,
            rotation_w: br.read_f32()?,
            scale: br.read_vector3()?,
            scale_w: br.read_f32()?,
            name_id: br.read_i32()?,
            model_id: br.read_i32()?,
            face_data_index: br.read_i32()?,
            unk3c: br.read_i32()?,
            face_count: br.read_i32()?,
            unk44: 0.0,
            unk50: 0,
            ..Self::default()
        };
        let mut connected_count = 0;
        if layout == NavmeshLayout::EldenRing {
            navmesh.unk44 = br.read_f32()?;
        } else {
            connected_count = br.read_i32()?;
        }
        let gate_nodes = (br.read_i16()?, br.read_i16()?);
        navmesh.unk4c = br.read_i32()?;

        if layout == NavmeshLayout::Old {
            let connected_count = count(connected_count)?;
            if connected_count > MAX_CONNECTED_NAVMESHES {
                return Err(Error::invalid_data(format!("A navmesh has {connected_count} connected navmeshes")));
            }
            navmesh.connected_navmeshes = br.read_i32s(connected_count)?;
            for _ in connected_count..MAX_CONNECTED_NAVMESHES {
                br.assert_i32(&[-1])?;
            }
            return Ok((navmesh, gate_nodes));
        }

        let value50 = br.read_i32()?;
        navmesh.unk54 = br.read_i32()?;
        navmesh.unk58 = br.read_i32()?;
        navmesh.unk5c = br.read_i32()?;
        if layout == NavmeshLayout::Compact {
            navmesh.connected_navmeshes = get_i32s(br, budget, value50, connected_count)?;
        } else {
            navmesh.unk50 = value50;
            navmesh.connected_navmeshes = br.read_i32s(ELDEN_RING_CONNECTED_NAVMESHES)?;
        }
        Ok((navmesh, gate_nodes))
    }

    fn write(&self, bw: &mut Writer, layout: NavmeshLayout, index: usize, gate_node_index: i16) -> Result<()> {
        bw.write_vector3(self.position);
        bw.write_f32(self.position_w);
        bw.write_vector3(self.rotation);
        bw.write_f32(self.rotation_w);
        bw.write_vector3(self.scale);
        bw.write_f32(self.scale_w);
        bw.write_i32s(&[self.name_id, self.model_id, self.face_data_index, self.unk3c, self.face_count]);
        if layout == NavmeshLayout::EldenRing {
            bw.write_f32(self.unk44);
        } else {
            bw.write_i32(len32(&self.connected_navmeshes)?);
        }
        bw.write_i16s(&[gate_node_index, len16(&self.gate_nodes, "gate nodes of a navmesh")?]);
        bw.write_i32(self.unk4c);

        let (max_connected, filler) = match layout {
            NavmeshLayout::Compact => {
                bw.reserve_i32(format!("ConnectedNavmeshesOffset{index}"))?;
                bw.write_i32s(&[self.unk54, self.unk58, self.unk5c]);
                return Ok(());
            }
            NavmeshLayout::EldenRing => {
                bw.write_i32s(&[self.unk50, self.unk54, self.unk58, self.unk5c]);
                (ELDEN_RING_CONNECTED_NAVMESHES, 0)
            }
            NavmeshLayout::Old => (MAX_CONNECTED_NAVMESHES, -1),
        };
        if self.connected_navmeshes.len() > max_connected {
            return Err(Error::invalid_operation(format!(
                "Navmesh {index} has {} connected navmeshes, but {max_connected} are the most this version can have",
                self.connected_navmeshes.len()
            )));
        }
        bw.write_i32s(&self.connected_navmeshes);
        for _ in self.connected_navmeshes.len()..max_connected {
            bw.write_i32(filler);
        }
        Ok(())
    }
}

fn write_navmeshes(bw: &mut Writer, navmeshes: &Section<Navmesh>, file_version: NvaVersion) -> Result<()> {
    let layout = NavmeshLayout::new(file_version, navmeshes.version);
    let mut gate_node_count = 0;
    for (i, navmesh) in navmeshes.entries.iter().enumerate() {
        let gate_node_index = match navmesh.empty_gate_node_index {
            Some(index) if navmesh.gate_nodes.is_empty() => index,
            // Not used without gate nodes, so it doesn't matter there that the count can be too high
            _ if navmesh.gate_nodes.is_empty() => gate_node_count as i16,
            _ => i16::try_from(gate_node_count)
                .map_err(|_| Error::invalid_operation("There are too many gate nodes for the format"))?,
        };
        navmesh.write(bw, layout, i, gate_node_index)?;
        gate_node_count += navmesh.gate_nodes.len();
    }
    if layout == NavmeshLayout::Compact {
        for (i, navmesh) in navmeshes.entries.iter().enumerate() {
            let offset = pos32(bw)?;
            bw.fill_i32(format!("ConnectedNavmeshesOffset{i}"), offset)?;
            bw.write_i32s(&navmesh.connected_navmeshes);
        }
    }
    Ok(())
}

impl GateNode {
    /// `wide` is for the longer nodes of the Duskbloods.
    fn read(br: &mut Reader, budget: &mut Budget, version: i32, wide: bool) -> Result<Self> {
        let mut node = Self {
            position: br.read_vector3()?,
            connected_navmesh_index: br.read_i16()?,
            node_sub_id: br.read_i16()?,
            ..Self::default()
        };
        if version < 2 {
            node.neighbour_gate_node_costs = br.read_i16s(MAX_GATE_NODE_COSTS)?;
            return Ok(node);
        }
        let cost_count = br.read_i32()?;
        node.unk14 = br.read_i32()?;
        let costs_offset;
        if wide {
            node.unk18 = br.read_i64()?;
            costs_offset = br.read_i64()?;
        } else {
            costs_offset = br.read_i32()?.into();
            br.assert_i32(&[0])?;
        }
        if let Ok(cost_count @ 1..) = usize::try_from(cost_count) {
            budget.take(cost_count, 2)?;
            node.neighbour_gate_node_costs = br.get_i16s(costs_offset, cost_count)?;
        }
        Ok(node)
    }
}

fn write_gate_nodes(bw: &mut Writer, nodes: &[&GateNode], version: i32, wide: bool) -> Result<()> {
    for (i, node) in nodes.iter().enumerate() {
        bw.write_vector3(node.position);
        bw.write_i16s(&[node.connected_navmesh_index, node.node_sub_id]);
        let costs = &node.neighbour_gate_node_costs;
        if version < 2 {
            if costs.len() > MAX_GATE_NODE_COSTS {
                return Err(Error::invalid_operation(format!(
                    "Gate node {i} has {} costs, but {MAX_GATE_NODE_COSTS} are the most this version can have",
                    costs.len()
                )));
            }
            bw.write_i16s(costs);
            for _ in costs.len()..MAX_GATE_NODE_COSTS {
                bw.write_i16(-1);
            }
            continue;
        }
        bw.write_i32s(&[len32(costs)?, node.unk14]);
        if wide {
            bw.write_i64(node.unk18);
            bw.reserve_i64(format!("CostsOffset{i}"))?;
        } else {
            bw.reserve_i32(format!("CostsOffset{i}"))?;
            bw.write_i32(0);
        }
    }
    if version >= 2 {
        for (i, node) in nodes.iter().enumerate() {
            let costs = &node.neighbour_gate_node_costs;
            let offset = if costs.is_empty() { 0 } else { pos32(bw)? };
            if wide {
                bw.fill_i64(format!("CostsOffset{i}"), offset.into())?;
            } else {
                bw.fill_i32(format!("CostsOffset{i}"), offset)?;
            }
            bw.write_i16s(costs);
        }
    }
    Ok(())
}

// -------------------------------------------------------------------------------------------------------- Connectors

/// A connector, and where its connections are.
pub(crate) struct RawConnector {
    connector: Connector,
    pub nav_mesh_connection_index: i32,
    nav_mesh_connection_count: i32,
    pub graph_connection_index: i32,
    graph_connection_count: i32,
}

impl RawConnector {
    pub fn read(br: &mut Reader) -> Result<Self> {
        let mut connector =
            Connector { main_name_id: br.read_i32()?, target_name_id: br.read_i32()?, ..Connector::default() };
        let nav_mesh_connection_count = br.read_i32()?;
        let graph_connection_count = br.read_i32()?;
        let nav_mesh_connection_index = br.read_i32()?;
        connector.unk14 = br.read_i32()?;
        let graph_connection_index = br.read_i32()?;
        connector.unk1c = br.read_i32()?;
        Ok(Self {
            connector,
            nav_mesh_connection_index,
            nav_mesh_connection_count,
            graph_connection_index,
            graph_connection_count,
        })
    }

    pub fn take_connections(
        self,
        budget: &mut Budget,
        nav_mesh_connections: &[NavMeshConnection],
        graph_connections: &[GraphConnection],
    ) -> Result<Connector> {
        let nav_mesh_connections = part(
            nav_mesh_connections,
            self.nav_mesh_connection_index,
            self.nav_mesh_connection_count,
            "navmesh connections",
        )?;
        let graph_connections =
            part(graph_connections, self.graph_connection_index, self.graph_connection_count, "graph connections")?;
        budget.take(nav_mesh_connections.len(), 0x10)?;
        budget.take(graph_connections.len(), 8)?;
        Ok(Connector {
            nav_mesh_connections: nav_mesh_connections.to_vec(),
            graph_connections: graph_connections.to_vec(),
            ..self.connector
        })
    }
}

/// Writes the connectors for connections that are all stored in the same order.
pub(crate) fn write_connectors(bw: &mut Writer, connectors: &[Connector]) -> Result<()> {
    let too_many = || Error::invalid_operation("There are too many connections for the format");
    let (mut nav_mesh_connection_index, mut graph_connection_index) = (0i32, 0i32);
    for connector in connectors {
        let nav_mesh_connection_count = len32(&connector.nav_mesh_connections)?;
        let graph_connection_count = len32(&connector.graph_connections)?;
        bw.write_i32s(&[connector.main_name_id, connector.target_name_id]);
        bw.write_i32s(&[nav_mesh_connection_count, graph_connection_count]);
        bw.write_i32s(&[nav_mesh_connection_index, connector.unk14, graph_connection_index, connector.unk1c]);
        nav_mesh_connection_index =
            nav_mesh_connection_index.checked_add(nav_mesh_connection_count).ok_or_else(too_many)?;
        graph_connection_index = graph_connection_index.checked_add(graph_connection_count).ok_or_else(too_many)?;
    }
    Ok(())
}

impl NavMeshConnection {
    pub(crate) fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            face_index: br.read_i32()?,
            edge_index: br.read_i32()?,
            opposite_face_index: br.read_i32()?,
            opposite_edge_index: br.read_i32()?,
        })
    }

    pub(crate) fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.face_index, self.edge_index, self.opposite_face_index, self.opposite_edge_index]);
    }
}

impl GraphConnection {
    pub(crate) fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { node_index: br.read_i32()?, opposite_node_index: br.read_i32()? })
    }

    pub(crate) fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.node_index, self.opposite_node_index]);
    }
}

// ----------------------------------------------------------------------------------------------------- Other entries

impl FaceData {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { unk00: br.read_i32()?, unk04: br.read_i32()? })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.unk00, self.unk04]);
    }
}

impl NodeBank {
    fn read(br: &mut Reader) -> Result<Self> {
        let bank_id = br.read_i32()?;
        let face_count = count(br.read_i32()?)?;
        let entity_id = br.read_i32()?;
        let unk0c = br.read_i32()?;
        if face_count > MAX_NODE_BANK_FACES {
            return Err(Error::invalid_data(format!("A node bank has {face_count} faces")));
        }
        let faces =
            read_list(face_count, || Ok(NodeBankFace { face_index: br.read_i32()?, collision_id: br.read_i32()? }))?;
        for _ in face_count..MAX_NODE_BANK_FACES {
            br.assert_i64(&[0])?;
        }
        Ok(Self { bank_id, faces, entity_id, unk0c })
    }

    fn write(&self, bw: &mut Writer) -> Result<()> {
        if self.faces.len() > MAX_NODE_BANK_FACES {
            return Err(Error::invalid_operation(format!(
                "Node bank {} has {} faces, but {MAX_NODE_BANK_FACES} are the most it can have",
                self.bank_id,
                self.faces.len()
            )));
        }
        bw.write_i32s(&[self.bank_id, len32(&self.faces)?, self.entity_id, self.unk0c]);
        for face in &self.faces {
            bw.write_i32s(&[face.face_index, face.collision_id]);
        }
        for _ in self.faces.len()..MAX_NODE_BANK_FACES {
            bw.write_i64(0);
        }
        Ok(())
    }
}

impl Entry3 {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { vectors: read_vectors(br)? })
    }

    fn write(&self, bw: &mut Writer) {
        self.vectors.iter().for_each(|&vector| bw.write_vector4(vector));
    }
}

fn read_vectors<const N: usize>(br: &mut Reader) -> Result<[Vector4; N]> {
    let mut vectors = [Vector4::default(); N];
    for vector in &mut vectors {
        *vector = br.read_vector4()?;
    }
    Ok(vectors)
}

impl LevelConnector {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            position: br.read_vector3()?,
            position_w: br.read_f32()?,
            navmesh_id: br.read_i32()?,
            unk14: br.read_i32()?,
            unk18: br.read_i32()?,
            unk1c: br.read_i32()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_vector3(self.position);
        bw.write_f32(self.position_w);
        bw.write_i32s(&[self.navmesh_id, self.unk14, self.unk18, self.unk1c]);
    }
}

impl Entry9 {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { unk00: br.read_i32()?, unk04: br.read_i32()?, unk08: br.read_i32()?, unk0c: br.read_i32()? })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.unk00, self.unk04, self.unk08, self.unk0c]);
    }
}

impl Entry10 {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            unk00: br.read_vector4()?,
            unk10: br.read_i32()?,
            unk14: br.read_i32()?,
            unk18: br.read_i32()?,
            unk1c: br.read_i32()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_vector4(self.unk00);
        bw.write_i32s(&[self.unk10, self.unk14, self.unk18, self.unk1c]);
    }
}

impl Entry11 {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { unk00: br.read_i32()?, unk04: br.read_i32()?, unk08: br.read_i32()?, unk0c: br.read_i32()? })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.unk00, self.unk04, self.unk08, self.unk0c]);
    }
}

impl Entry13 {
    fn read(br: &mut Reader) -> Result<Self> {
        let vectors = read_vectors(br)?;
        let mut ints = [0; 8];
        for value in &mut ints {
            *value = br.read_i32()?;
        }
        Ok(Self { vectors, ints })
    }

    fn write(&self, bw: &mut Writer) {
        self.vectors.iter().for_each(|&vector| bw.write_vector4(vector));
        bw.write_i32s(&self.ints);
    }
}

impl Entry14 {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            position: br.read_vector3()?,
            unk0c: br.read_f32()?,
            unk10: br.read_f32()?,
            unk14: br.read_i32()?,
            unk18: br.read_i32()?,
            unk1c: br.read_i32()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_vector3(self.position);
        bw.write_f32(self.unk0c);
        bw.write_f32(self.unk10);
        bw.write_i32s(&[self.unk14, self.unk18, self.unk1c]);
    }
}

// ------------------------------------------------------------------------------------------------------- Point lists

/// How many values of the header are before the number of points, and how many there are without it.
fn point_list_layout(index: i32) -> (usize, usize) {
    if index == 13 {
        (4, POINT_LIST_HEADER_13)
    } else {
        (3, POINT_LIST_HEADER)
    }
}

fn read_point_lists(br: &mut Reader, budget: &mut Budget, index: i32) -> Result<Section<PointList>> {
    let (before_count, header_length) = point_list_layout(index);
    read_section(br, budget, index, &[1], |br, budget, _| {
        let mut header = br.read_i32s(before_count)?;
        let point_count = br.read_i32()?;
        header.extend(br.read_i32s(header_length - before_count)?);
        let offset = br.read_i64()?;
        let mut points = Vec::new();
        if let Ok(point_count @ 1..) = usize::try_from(point_count) {
            budget.take(point_count, 0x10)?;
            points = br.at(offset, |br| read_list(point_count, || br.read_vector4()))?;
        }
        Ok(PointList { header, points })
    })
}

fn write_point_lists(bw: &mut Writer, index: i32, section: &Option<Section<PointList>>) -> Result<bool> {
    let (before_count, header_length) = point_list_layout(index);
    write_optional(bw, index, section, |bw, section| {
        for (i, list) in section.entries.iter().enumerate() {
            if list.header.len() != header_length {
                return Err(Error::invalid_operation(format!(
                    "Point lists of section {index} need a header of {header_length} values, and list {i} has {}",
                    list.header.len()
                )));
            }
            bw.write_i32s(&list.header[..before_count]);
            bw.write_i32(len32(&list.points)?);
            bw.write_i32s(&list.header[before_count..]);
            bw.reserve_i64(format!("PointsOffset{i}"))?;
        }
        for (i, list) in section.entries.iter().enumerate() {
            let offset = if list.points.is_empty() { 0 } else { bw.position() };
            bw.fill_i64(format!("PointsOffset{i}"), offset)?;
            list.points.iter().for_each(|&point| bw.write_vector4(point));
        }
        Ok(())
    })
}
