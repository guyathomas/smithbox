use crate::bank::{Object, Objects};
use crate::data::Data;
use indexmap::{IndexMap, IndexSet};
use sb_io::{Error, Result};
use serde::Serialize;
use std::collections::HashSet;

/// The objects of a Wwise bank that lead from an event to the wems it can play: events have actions, actions start a node,
/// and below that node are the sounds and music tracks with the wems. Only this much of an object is read. What containers
/// say about order, conditions and parameters isn't.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WwiseHirc {
    pub version: u32,
    pub nodes: IndexMap<u32, Node>,
    pub actions: IndexMap<u32, Action>,
    pub events: Vec<HircEvent>,
    /// The number of objects that couldn't be read, and are missing.
    pub parse_errors: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Node {
    pub kind: NodeType,
    /// 0 if there is none. It can be in another bank.
    pub parent_id: u32,
    /// The wems of a sound (one) or a music track (one for each clip).
    pub source_ids: Vec<u32>,
    /// The nodes that have this one as their parent.
    pub children: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NodeType {
    Sound,
    RanSeq,
    Switch,
    ActorMixer,
    Layer,
    MusicSegment,
    MusicTrack,
    MusicSwitch,
    MusicRanSeq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Action {
    pub action_type: u16,
    pub target_id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HircEvent {
    pub id: u32,
    pub action_ids: Vec<u32>,
}

/// Nodes deeper than this below the one an event plays are left out, which ends circles.
const MAX_DEPTH: usize = 64;

/// Clip, wem and event ID (u32), and four times (f64).
const PLAYLIST_ITEM_SIZE: i32 = 4 + 4 + 4 + 8 * 4;

impl NodeType {
    fn from_object(kind: u8) -> Option<Self> {
        Some(match kind {
            2 => Self::Sound,
            5 => Self::RanSeq,
            6 => Self::Switch,
            7 => Self::ActorMixer,
            9 => Self::Layer,
            10 => Self::MusicSegment,
            11 => Self::MusicTrack,
            12 => Self::MusicSwitch,
            13 => Self::MusicRanSeq,
            _ => return None,
        })
    }
}

impl Action {
    pub fn is_play(&self) -> bool {
        self.action_type >> 8 == 0x04
    }

    pub fn is_stop(&self) -> bool {
        self.action_type >> 8 == 0x01
    }
}

impl WwiseHirc {
    /// Reads the HIRC chunk of a bank, with what [`WwiseBank`](crate::WwiseBank) has as `hirc_body` and `version`.
    pub fn read(data: &[u8], hirc_body: usize, version: u32) -> Result<Self> {
        let d = Data(data);
        let mut hirc = Self { version, ..Self::default() };
        for object in Objects::new(d, hirc_body as i64, i64::MAX, &mut d.budget())? {
            if hirc.read_object(d, object?).is_err() {
                hirc.parse_errors += 1;
            }
        }

        let parents: Vec<_> = hirc.nodes.iter().map(|(&id, node)| (id, node.parent_id)).collect();
        for (id, parent_id) in parents {
            if parent_id != 0 {
                if let Some(parent) = hirc.nodes.get_mut(&parent_id) {
                    parent.children.push(id);
                }
            }
        }
        Ok(hirc)
    }

    fn read_object(&mut self, d: Data, Object { kind, body, end }: Object) -> Result<()> {
        let id = d.u32(body)?;
        let mut r = Fields { d, q: body + 4, start: body, end };
        match kind {
            3 => {
                let action = Action { action_type: d.u16(body + 4)?, target_id: d.u32(body + 6)? };
                self.actions.insert(id, action);
            }
            4 => {
                let count = if self.version <= 122 { r.u32()? } else { r.var_uint()? };
                r.check_count(count, 4)?;
                let action_ids = (0..count).map(|_| r.u32()).collect::<Result<_>>()?;
                r.check_end()?;
                self.events.push(HircEvent { id, action_ids });
            }
            _ => {
                let Some(kind) = NodeType::from_object(kind) else { return Ok(()) };
                let mut source_ids = Vec::new();
                match kind {
                    NodeType::Sound => source_ids.push(r.source()?),
                    NodeType::MusicTrack => {
                        r.q += 1; // Flags
                        source_ids = r.sources()?;
                        r.skip_track_items()?;
                    }
                    NodeType::MusicSegment | NodeType::MusicSwitch | NodeType::MusicRanSeq => r.q += 1, // Flags
                    _ => {}
                }
                let parent_id = r.parent_id(self.version)?;
                self.nodes.insert(id, Node { kind, parent_id, source_ids, children: Vec::new() });
            }
        }
        Ok(())
    }

    /// The wems an event can play, as far as they are played by nodes of this bank.
    pub fn event_media(&self, event: &HircEvent) -> IndexSet<u32> {
        let mut media = IndexSet::new();
        let mut targets = HashSet::new();
        for action in event.action_ids.iter().filter_map(|id| self.actions.get(id)).filter(|action| action.is_play()) {
            if targets.insert(action.target_id) {
                self.collect_media(action.target_id, &mut media, 0);
            }
        }
        media
    }

    /// The wems a node can play: its own, and those of all nodes below it.
    fn collect_media(&self, id: u32, media: &mut IndexSet<u32>, depth: usize) {
        let Some(node) = self.nodes.get(&id).filter(|_| depth <= MAX_DEPTH) else { return };
        media.extend(&node.source_ids);
        for &child in &node.children {
            self.collect_media(child, media, depth + 1);
        }
    }
}

/// Reads the fields of an object one by one.
struct Fields<'a> {
    d: Data<'a>,
    q: i64,
    start: i64,
    end: i64,
}

impl Fields<'_> {
    fn u8(&mut self) -> Result<u8> {
        self.q += 1;
        self.d.u8(self.q - 1)
    }

    fn u32(&mut self) -> Result<u32> {
        self.q += 4;
        self.d.u32(self.q - 4)
    }

    /// Seven bits in each byte, the highest first. The top bit says that there are more.
    fn var_uint(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..5 {
            let b = self.u8()?;
            value = value << 7 | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                break;
            }
        }
        Ok(value)
    }

    fn check_end(&self) -> Result<()> {
        if self.q > self.end {
            return Err(Error::invalid_data(format!("The object ends at 0x{:X}, before its fields do", self.end)));
        }
        Ok(())
    }

    /// Fails for a count that can't be right before anything is read for it. C# reads on, and seldom gets to an end, with
    /// what it found in other objects. It also gets there if the counts of a track lead back again and again (points of -1).
    fn check_count(&self, count: u32, size: i64) -> Result<()> {
        // What was read before can lead back to before the object
        if self.q.max(self.start) + i64::from(count) * size > self.end {
            return Err(Error::invalid_data(format!("{count} entries don't fit at 0x{:X}", self.q)));
        }
        Ok(())
    }

    /// Plug-in ID, stream type (u8), ID of the wem, size in memory, flags (u8). Generated sounds have parameters after it.
    fn source(&mut self) -> Result<u32> {
        let plugin_id = self.u32()?;
        self.q += 1;
        let source_id = self.u32()?;
        self.q += 4 + 1;
        if plugin_id & 0x0F == 2 {
            self.q += i64::from(self.u32()? as i32);
        }
        Ok(source_id)
    }

    fn sources(&mut self) -> Result<Vec<u32>> {
        let count = self.u32()?;
        self.check_count(count, 14)?;
        (0..count).map(|_| self.source()).collect()
    }

    /// The clips of a music track and what changes over their time. C# multiplies the counts in 32 bits.
    fn skip_track_items(&mut self) -> Result<()> {
        let items = self.u32()?;
        self.q += i64::from((items as i32).wrapping_mul(PLAYLIST_ITEM_SIZE));
        if items > 0 {
            self.q += 4; // Number of subtracks
        }
        let automations = self.u32()?;
        self.check_count(automations, 12)?;
        for _ in 0..automations {
            self.q += 8; // Clip and type
            let points = self.u32()?;
            self.q += i64::from((points as i32).wrapping_mul(12));
        }
        Ok(())
    }

    /// Reads the start of the fields all nodes have: effects, metadata and output bus, then the parent.
    fn parent_id(&mut self, version: u32) -> Result<u32> {
        self.q += 1; // Whether the parent's effects are overridden
        let effects = i64::from(self.u8()?);
        if version <= 136 {
            if effects > 0 {
                self.q += 1 + effects * 7; // Bypass flags, then for each u8 index, u32 ID and two u8 flags
            }
            self.q += 1; // Whether the parent's attachments are overridden
        } else {
            self.q += effects * 7;
            self.q += 1; // Whether the parent's metadata is overridden
            self.q += i64::from(self.u8()?) * 6; // For each u8 index, u32 ID and a u8 flag
        }
        self.q += 4; // Output bus
        let parent_id = self.u32()?;
        self.check_end()?;
        Ok(parent_id)
    }
}
