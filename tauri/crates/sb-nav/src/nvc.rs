use crate::nva::{write_connectors, Connector, GraphConnection, NavMeshConnection, RawConnector};
use crate::util::{count, pos32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// The connections between the navmeshes of two neighbouring ER maps, loaded when both maps are. Named after them, as
/// mAA_BB_CC_DD_mAA_BB_CC_DD. Extension: .nvc
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nvc {
    /// 1 to 3; 3 in every retail file.
    pub version: i32,
    /// The UID of the first map: `unk00` of the entry in section 11 of its NVA. The number in the map's name is another.
    pub map_uid: u32,
    /// The UID of the second map.
    pub opposite_map_uid: u32,
    /// Pairs of a navmesh of the first map and one of the second.
    pub connectors: Vec<Connector>,
}

const CONNECTOR_SECTION: i32 = 0;
const NAV_MESH_CONNECTION_SECTION: i32 = 1;
const GRAPH_CONNECTION_SECTION: i32 = 2;
const MAP_SECTION: i32 = 3;
const SECTION_4: i32 = 4;

impl Default for Nvc {
    fn default() -> Self {
        Self { version: 3, map_uid: 0, opposite_map_uid: 0, connectors: Vec::new() }
    }
}

impl SoulsFile for Nvc {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x10 && br.get_ascii_len(0, 4)? == "NVMC")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["NVMC"])?;
        let mut nvc = Self { version: br.assert_i32(&[1, 2, 3])?, ..Self::default() };
        br.read_i32()?; // File size
        let section_count = count(br.read_i32()?)?;

        let budget = &mut Budget::new(br);
        let mut connectors: Vec<RawConnector> = Vec::new();
        let mut nav_mesh_connections: Vec<NavMeshConnection> = Vec::new();
        let mut graph_connections: Vec<GraphConnection> = Vec::new();
        for _ in 0..section_count {
            budget.take(1, 0x10)?;
            let section = br.read_i32()?;
            br.assert_i32(&[1])?;
            let length = br.read_i32()?;
            let entry_count = count(br.read_i32()?)?;
            let start = br.position();
            match section {
                MAP_SECTION => {
                    nvc.map_uid = br.read_u32()?;
                    nvc.opposite_map_uid = br.read_u32()?;
                    br.assert_i32(&[0])?;
                    br.assert_i32(&[0])?;
                }
                CONNECTOR_SECTION => read_section(br, budget, entry_count, &mut connectors, RawConnector::read)?,
                NAV_MESH_CONNECTION_SECTION => {
                    read_section(br, budget, entry_count, &mut nav_mesh_connections, NavMeshConnection::read)?
                }
                GRAPH_CONNECTION_SECTION => {
                    read_section(br, budget, entry_count, &mut graph_connections, GraphConnection::read)?
                }
                // Empty in every retail file, so nothing is known about its entries
                SECTION_4 if entry_count == 0 && length == 0 => {}
                SECTION_4 => {
                    return Err(Error::invalid_data(format!("NVC section 4 has {entry_count} unknown entries")));
                }
                _ => return Err(Error::invalid_data(format!("Unknown NVC section type {section}"))),
            }
            br.set_position(start + i64::from(length));
        }

        for connector in connectors {
            // Unlike in an NVA, where empty lists can be anywhere
            let exists = |index: i32, length: usize| usize::try_from(index).is_ok_and(|index| index <= length);
            if !exists(connector.nav_mesh_connection_index, nav_mesh_connections.len())
                || !exists(connector.graph_connection_index, graph_connections.len())
            {
                return Err(Error::invalid_data("A connector's connections are outside their list"));
            }
            nvc.connectors.push(connector.take_connections(budget, &nav_mesh_connections, &graph_connections)?);
        }
        Ok(nvc)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_ascii("NVMC", false);
        bw.write_i32(self.version);
        bw.reserve_i32("FileSize")?;
        bw.write_i32(5);

        // The sections are in the order of the games' files
        write_section(bw, MAP_SECTION, 1, |bw| {
            bw.write_u32s(&[self.map_uid, self.opposite_map_uid, 0, 0]);
            Ok(())
        })?;
        write_section(bw, CONNECTOR_SECTION, self.connectors.len(), |bw| write_connectors(bw, &self.connectors))?;
        let count = self.connectors.iter().map(|connector| connector.nav_mesh_connections.len()).sum();
        write_section(bw, NAV_MESH_CONNECTION_SECTION, count, |bw| {
            self.connectors.iter().flat_map(|c| &c.nav_mesh_connections).for_each(|connection| connection.write(bw));
            Ok(())
        })?;
        let count = self.connectors.iter().map(|connector| connector.graph_connections.len()).sum();
        write_section(bw, GRAPH_CONNECTION_SECTION, count, |bw| {
            self.connectors.iter().flat_map(|c| &c.graph_connections).for_each(|connection| connection.write(bw));
            Ok(())
        })?;
        write_section(bw, SECTION_4, 0, |_| Ok(()))?;

        let size = pos32(bw)?;
        bw.fill_i32("FileSize", size)
    }
}

/// Adds the entries of a section to those of the same kind that there already are.
fn read_section<T>(
    br: &mut Reader,
    budget: &mut Budget,
    entry_count: usize,
    entries: &mut Vec<T>,
    read: impl Fn(&mut Reader) -> Result<T>,
) -> Result<()> {
    for _ in 0..entry_count {
        let start = br.position();
        entries.push(read(br)?);
        // Sections can overlap if their lengths are wrong
        budget.take((br.position() - start) as usize, 1)?;
    }
    Ok(())
}

fn write_section(
    bw: &mut Writer,
    section: i32,
    entry_count: usize,
    write: impl FnOnce(&mut Writer) -> Result<()>,
) -> Result<()> {
    let entry_count =
        i32::try_from(entry_count).map_err(|_| Error::invalid_operation("A list is too long for the format"))?;
    bw.write_i32s(&[section, 1]);
    bw.reserve_i32("SectionLength")?;
    bw.write_i32(entry_count);

    let start = pos32(bw)?;
    write(bw)?;
    let length = pos32(bw)? - start;
    // Only graph connections can need it, which no retail file has; an NVA pads them like this
    if length % 0x10 != 0 {
        bw.write_pattern((0x10 - length % 0x10) as usize, 0xFF);
    }
    let length = pos32(bw)? - start;
    bw.fill_i32("SectionLength", length)
}
