use crate::reader::GameFileReader;
use crate::work::Work;
use crate::{GameFile, GameReadReport, ReadError};

/// 143C2B710, NR 143AB0D50: vertex type -> DXGI format. A type with no format gives the GPU an input it can't use.
/// Types 0x30 and up are past the end of the table.
const TYPE_FORMATS: [u8; 0x30] = [
    0x29, 0x10, 0x06, 0x02, 0x2B, 0x12, 0x04, 0x2A, 0x11, 0x03, 0, 0, 0, 0, 0, 0, //
    0x1C, 0x1E, 0x20, 0x1C, 0x1F, 0x26, 0x0E, 0x24, 0x0C, 0x25, 0x0D, 0x23, 0x0B, 0x19, 0, 0x18, //
    0, 0x19, 0, 0x18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x22, 0x0A, 0x1E,
];

/// Marks a vertex buffer that uses the data of another.
const SHARED: u32 = 0x1000_0000;

/// Reads a FLVER2 as the games do. Addresses are eldenring.exe's unless marked NR, DSR or DS2.
pub(crate) struct FlverGameReader;

impl GameFileReader for FlverGameReader {
    fn name(&self) -> &'static str {
        "FlverGameReader"
    }

    fn handles(&self, _: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.has(0, 0x80) && file.starts_with(b"FLVER\0"))
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        match Model::open(file, report)? {
            Some(mut model) => model.check(),
            None => Ok(()),
        }
    }
}

/// Entries of one size, one after another.
#[derive(Clone, Copy)]
struct Table {
    start: i64,
    size: i64,
    count: u32,
}

impl Table {
    fn at(self, index: u32) -> i64 {
        self.start + i64::from(index) * self.size
    }
}

struct Model<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    version: u32,
    /// Bits of an index, or 0 when each face set says it
    index_size: u8,
    /// How many vectors the bounding box of a mesh has: 1 for two, 2 for three
    bounds_kind: u8,
    /// Where the geometry block is, and how long it can be
    data: (i64, i64),
    dummies: Table,
    materials: Table,
    nodes: Table,
    meshes: Table,
    face_sets: Table,
    buffers: Table,
    layouts: Table,
    textures: Table,
    bone_ranges: Table,
}

impl<'a, 'r> Model<'a, 'r> {
    /// Checks the header and finds the tables. None when the rest of the file can't be read, or the game doesn't.
    fn open(file: GameFile<'a>, report: &'r mut GameReadReport) -> Result<Option<Self>, ReadError> {
        let game = report.game;
        // Byte 6 'B' makes the binder (141A9A5F0) swap a big endian file, which neither game needs
        if file.u8(6)? == b'B' {
            let message = format!(
                "The model is big endian, which {}'s own models never are, so it was not checked further.",
                game.name
            );
            report.notice("FLVER-Endian", 6, message);
            return Ok(None);
        }

        let version = file.u32(8)?;
        // 141A9A5F0 (upper bound), 141A9B7B0 (lower bound); NR 141C4F970, 141C50930
        if version < 0x20000 || version > game.flver_newest || version == game.flver_refused {
            let message = format!(
                "Version 0x{version:X} is not one {} loads (its own models use 0x{:X}). The model will be missing in \
                 game.",
                game.name, game.flver_own
            );
            report.fatal("FLVER-Version", 8, message);
            return Ok(None);
        }

        // 141A9B7B0 refuses the model unless both are set. From 0x2001E on the second is not needed (NR 141C50930).
        // DSR 14020D910 looks at neither.
        let is_plain = game.flver_plain;
        if !is_plain && file.u8(0x49)? == 0 {
            report.fatal(
                "FLVER-Gate",
                0x49,
                "The model's Unicode flag is off. The game refuses models without it, so it will be missing in game.",
            );
        }
        let unk68 = file.u32(0x68)?;
        if !is_plain && game.flver_unk68 && version < 0x2001E && unk68 & 4 == 0 {
            let message = format!(
                "Header value Unk68 is {unk68}. The game refuses models of version 0x{version:X} without bit 4 in it, \
                 so the model will be missing in game."
            );
            report.fatal("FLVER-Gate", 0x68, message);
        }

        // The tables follow each other, placed from the counts alone (141A9A5F0). Version 2001B moves the later ones.
        if version < game.flver_oldest || version > game.flver_known {
            let message = format!(
                "Version 0x{version:X} is not one {}'s own models use. The game loads it, but only the header was \
                 checked.",
                game.name
            );
            report.notice("FLVER-OldVersion", 8, message);
            return Ok(None);
        }

        // NR 141C4F970: extra tables inside the geometry block, which none of the game's own models have
        if version >= 0x2001B && unk68 & 8 != 0 {
            let message = format!(
                "Header value Unk68 is {unk68}, which adds tables none of {}'s own models have. They were not checked.",
                game.name
            );
            report.notice("FLVER-ExtraTables", 0x68, message);
        }

        let mut end = 0x80;
        let mut table = |size: i64, count: u32| {
            let start = end;
            end += i64::from(count) * size;
            Table { start, size, count }
        };
        let dummies = table(0x40, file.u32(0x14)?);
        let materials = table(0x20, file.u32(0x18)?);
        let nodes = table(0x80, file.u32(0x1C)?);
        let meshes = table(0x30, file.u32(0x20)?);
        let face_sets = table(0x20, file.u32(0x50)?);
        let buffers = table(0x20, file.u32(0x24)?);
        let layouts = table(0x10, file.u32(0x54)?);
        let textures = table(0x20, file.u32(0x58)?);
        // NR 141C4F970: no bone ranges from 2001B on, and no edges from 2001E on
        table(0x30, if version < 0x2001E { file.u32(0x60)? } else { 0 });
        let bone_ranges = table(4, if version < 0x2001B && !is_plain { file.u32(0x64)? } else { 0 });

        // The whole block goes to the GPU as one buffer of this size (141A9BE60). DSR 14022D340 and DS2 140B64110 take
        // each part of it on its own, up to wherever that ends.
        let (data, mut data_length) = (i64::from(file.u32(0x0C)?), i64::from(file.u32(0x10)?));
        if game.flver_separate_parts {
            data_length = (file.len() - data).max(0);
        } else if !file.has(data, data_length) {
            let message = format!(
                "The geometry block (0x{data_length:X} bytes at 0x{data:X}) runs past the end of the file. The game \
                 will likely crash loading it."
            );
            report.fatal("FLVER-DataBlock", 0x0C, message);
        }

        Ok(Some(Self {
            file,
            report,
            version,
            index_size: file.u8(0x48)?,
            bounds_kind: file.u8(0x5D)?,
            data: (data, data_length),
            dummies,
            materials,
            nodes,
            meshes,
            face_sets,
            buffers,
            layouts,
            textures,
            bone_ranges,
        }))
    }

    fn check(&mut self) -> Result<(), ReadError> {
        self.check_nodes()?;
        if self.version >= 0x2001A {
            self.check_skeletons()?;
        }
        self.check_dummies()?;
        for i in 0..self.materials.count {
            self.check_material(i)?;
        }
        // DSR never looks at them
        if !self.report.game.flver_plain {
            for i in 0..self.layouts.count {
                self.check_layout(i)?;
            }
        }
        let largest = self.check_face_sets()?;
        for i in 0..self.buffers.count {
            self.check_buffer(i)?;
        }
        for i in 0..self.meshes.count {
            self.check_mesh(i, &largest)?;
        }
        Ok(())
    }

    /// The game copies names up to their terminator, so there must be one in the file.
    fn check_name(&mut self, field: i64) -> Result<(), ReadError> {
        let start = i64::from(self.file.u32(field)?);
        let mut end = start;
        while self.file.u16(end)? != 0 {
            end += 2;
        }
        Ok(())
    }

    fn check_nodes(&mut self) -> Result<(), ReadError> {
        let is_file_order = self.report.game.flver_file_order;
        let count = self.nodes.count;
        for i in 0..count {
            let o = self.nodes.at(i);
            self.check_name(o + 0x0C)?; // 141B082B0

            let parent = i64::from(self.parent(i)?);
            if parent >= count.into() {
                let message = format!(
                    "Node {i} has parent {parent}, but there are only {count} nodes. The game will read outside the \
                     model and may crash."
                );
                self.report.fatal("FLVER-NodeParent", o + 0x1C, message);
            // DSR 14022C600, DS2 140B61BD0 place the nodes one after another, each with what its parent's place is by
            // then
            } else if is_file_order && parent >= i.into() {
                let message = format!(
                    "Node {i} comes before its parent {parent}. The game places the nodes in the order of the file, so \
                     this one ends up in the wrong place."
                );
                self.report.wrong("FLVER-NodeOrder", o + 0x1C, message);
            }
        }
        if is_file_order {
            Ok(())
        } else {
            self.check_node_loops()
        }
    }

    /// 141B07D40 follows parents recursively, marking a node only once its parent is done.
    fn check_node_loops(&mut self) -> Result<(), ReadError> {
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            New,
            Followed,
            Done,
        }

        // As long as the file at most, because all nodes were read before
        let mut states = vec![State::New; self.nodes.count as usize];
        for i in 0..self.nodes.count {
            // Walks up until a finished node, then marks the path
            let mut next = Some(i);
            while let Some(at) = next.filter(|at| states[*at as usize] == State::New) {
                states[at as usize] = State::Followed;
                next = self.known_parent(at)?;
            }

            if let Some(at) = next.filter(|at| states[*at as usize] == State::Followed) {
                let message = format!("Node {at} is its own ancestor. The game follows parents until it crashes.");
                self.report.fatal("FLVER-NodeLoop", self.nodes.at(at) + 0x1C, message);
            }

            next = Some(i);
            while let Some(at) = next.filter(|at| states[*at as usize] == State::Followed) {
                states[at as usize] = State::Done;
                next = self.known_parent(at)?;
            }
        }
        Ok(())
    }

    fn parent(&self, node: u32) -> Result<i16, ReadError> {
        self.file.i16(self.nodes.at(node) + 0x1C)
    }

    /// None for a node without a parent, or with one that doesn't exist.
    fn known_parent(&self, node: u32) -> Result<Option<u32>, ReadError> {
        Ok(u32::try_from(self.parent(node)?).ok().filter(|parent| *parent < self.nodes.count))
    }

    fn check_skeletons(&mut self) -> Result<(), ReadError> {
        // After the bone ranges
        let at = self.bone_ranges.at(self.bone_ranges.count);
        let nodes = self.nodes.count;
        // 140B6D8A0: used only if the second list has one bone per node
        let count = u32::from(self.file.u16(at + 2)?);
        if nodes == 0 {
            return Ok(());
        }
        if count != nodes {
            let message = format!(
                "The All Skeletons list has {count} bones and the model {nodes} nodes. The game ignores the list \
                 unless they match."
            );
            self.report.notice("FLVER-SkeletonCount", at + 2, message);
            return Ok(());
        }

        let bones = Table { start: self.file.u32(at + 8)?.into(), size: 0x10, count };
        for i in 0..count {
            let o = bones.at(i) + 8;
            let node = i64::from(self.file.i16(o)?);
            // The node index is where the game writes the bone's parent
            if !(0..nodes.into()).contains(&node) {
                let message = format!(
                    "All Skeletons bone {i} is for node {node}, but there are only {nodes} nodes. The game will \
                     overwrite unrelated memory and may crash."
                );
                self.report.fatal("FLVER-SkeletonNode", o, message);
            }
        }
        Ok(())
    }

    fn check_dummies(&mut self) -> Result<(), ReadError> {
        let is_plain = self.report.game.flver_plain;
        for i in 0..self.dummies.count {
            let o = self.dummies.at(i);
            let parent = i64::from(self.file.i16(o + 0x1E)?);
            // 141B08770: with the byte at +2E set, the position is taken from the parent node without a check
            let is_attached = self.file.u8(o + 0x2E)? != 0;
            // DSR 140224710 uses the first node below 0
            if is_attached && (parent < 0 && !is_plain || parent >= self.nodes.count.into()) {
                let message = format!(
                    "Dummy {i} (reference {}) is placed relative to node {parent}, which doesn't exist. The game will \
                     read outside the model, so it is misplaced or crashes.",
                    self.file.i16(o + 0x1C)?
                );
                self.report.fatal("FLVER-DummyParent", o + 0x1E, message);
            }
        }
        Ok(())
    }

    fn check_material(&mut self, i: u32) -> Result<(), ReadError> {
        let o = self.materials.at(i);
        self.check_name(o)?; // 141A651D0, name
        self.check_name(o + 4)?; // and MTD path

        let (used, first) = (self.file.u32(o + 8)?, self.file.u32(o + 0x0C)?);
        let end = i64::from(first) + i64::from(used);
        if used > 0 && end > self.textures.count.into() {
            let message = format!(
                "Material {i} uses textures {first} to {}, but there are only {}. The game will read outside the model \
                 and may crash.",
                end - 1,
                self.textures.count
            );
            self.report.fatal("FLVER-MaterialTextures", o + 8, message);
        } else {
            for texture in 0..used {
                let texture = self.textures.at(first + texture);
                self.check_name(texture)?; // Path
                self.check_name(texture + 4)?; // Sampler name (141A9A510)
            }
        }

        // DSR: no use of the list was found
        if self.report.game.flver_plain {
            Ok(())
        } else {
            self.check_gx_list(i, o + 0x14)
        }
    }

    /// 141A9A400, 141B664B0: 0 = none, else items until ID 7FFFFFFF. No other ID ends the list, not even -1.
    fn check_gx_list(&mut self, material: u32, field: i64) -> Result<(), ReadError> {
        let mut at = i64::from(self.file.u32(field)?);
        if at == 0 {
            return Ok(());
        }
        loop {
            if !self.file.has(at, 0x0C) {
                let message = format!(
                    "Material {material}'s GX list has no end marker (0x7FFFFFFF). The game will read past the file \
                     and may crash."
                );
                self.report.fatal("FLVER-GxEnd", field, message);
                return Ok(());
            }
            let id = self.file.u32(at)?;
            if id == 0x7FFF_FFFF || self.report.game.flver_gx_zero_ends && id == 0 {
                return Ok(());
            }
            let size = self.file.i32(at + 8)?;
            if size <= 0 {
                let message =
                    format!("Material {material} has a GX item with size {size}. The game will freeze or crash on it.");
                self.report.fatal("FLVER-GxSize", at + 8, message);
                return Ok(());
            }
            at += i64::from(size);
        }
    }

    fn check_layout(&mut self, i: u32) -> Result<(), ReadError> {
        let game = self.report.game;
        let types = game.flver_types.unwrap_or(&TYPE_FORMATS);
        let members = self.members(i)?;
        self.file.span(members.start, i64::from(members.count) * members.size)?;

        for m in 0..members.count {
            let o = members.at(m);
            let (kind, semantic) = (self.file.u32(o + 8)?, self.file.u32(o + 0x0C)?);
            // 141B0E480
            if types.get(kind as usize).is_none_or(|format| *format == 0) {
                self.file.count(Work::MESSAGE)?;
                let message = format!(
                    "Buffer layout {i}, member {m} has type 0x{kind:X}, which {} has no format for. Meshes using it \
                     will be broken or missing.",
                    game.name
                );
                self.report.wrong("FLVER-LayoutType", o + 8, message);
            }
            if semantic >= game.flver_semantics {
                self.file.count(Work::MESSAGE)?;
                let message = format!(
                    "Buffer layout {i}, member {m} has semantic {semantic}, which {} doesn't know. Meshes using it \
                     will be broken or missing.",
                    game.name
                );
                self.report.wrong("FLVER-LayoutSemantic", o + 0x0C, message);
            }
        }
        Ok(())
    }

    fn members(&self, layout: u32) -> Result<Table, ReadError> {
        let o = self.layouts.at(layout);
        let (count, start) = (self.file.u32(o)?, self.file.u32(o + 0x0C)?);
        Ok(Table { start: start.into(), size: 0x14, count })
    }

    /// Gives the largest index of each face set, or None where it can't be read.
    fn check_face_sets(&mut self) -> Result<Vec<Option<u32>>, ReadError> {
        (0..self.face_sets.count).map(|i| self.check_face_set(i)).collect()
    }

    fn check_face_set(&mut self, i: u32) -> Result<Option<u32>, ReadError> {
        let game = self.report.game;
        let o = self.face_sets.at(i);
        let (count, at) = (self.file.u32(o + 8)?, i64::from(self.file.u32(o + 0x0C)?));
        let Some(bytes) = self.index_bytes(i, o, count, at)? else { return Ok(None) };

        if !game.flver_plain && at % bytes != 0 {
            let message = format!(
                "Face set {i}'s indices start at 0x{at:X}, which is not a multiple of {bytes}. The game rounds it \
                 down, so its triangles will be garbage."
            );
            self.report.wrong("FLVER-IndexAlign", o + 0x0C, message);
        }

        let (topology, culling) = (self.file.u8(o + 4)?, self.file.u8(o + 5)?);
        // NR 141CC6220: from 0x2001E on every face set is drawn as separate triangles
        if self.version >= 0x2001E && topology != 0 {
            let message = format!(
                "Face set {i} is a triangle strip. {} draws every face set of a version 0x{:X} model as separate \
                 triangles, so it will be garbled.",
                game.name, self.version
            );
            self.report.wrong("FLVER-StripIgnored", o + 4, message);
        }

        // Tables on the stack: topology 0..2 (141B0CB3D), culling 0..2 (141B0CB31)
        if i32::from(topology) > game.flver_topologies || culling > 2 {
            let message = format!(
                "Face set {i} has triangle strip value {topology} and cull value {culling}. The game knows only 0 to \
                 {} and 0 to 2.",
                game.flver_topologies
            );
            self.report.wrong("FLVER-FaceSetMode", o + 4, message);
        }

        let length = i64::from(count) * bytes;
        // DS2 140B64110 copies as many bytes as are said here, and draws the count
        if game.flver_index_lengths {
            let stored = self.file.u32(o + 0x10)?;
            if i64::from(stored) < length {
                let message = format!(
                    "Face set {i} has {count} indices, but its stored length is only 0x{stored:X} bytes. The game \
                     drops the rest, so triangles will be missing or garbage."
                );
                self.report.wrong("FLVER-IndexLength", o + 0x10, message);
            }
        }

        let (data, data_length) = self.data;
        if at + length > data_length {
            let message = format!(
                "Face set {i}'s indices run past the end of the geometry block. The mesh will be garbage, or the game \
                 will crash."
            );
            self.report.fatal("FLVER-IndexRange", o + 0x0C, message);
            return Ok(None);
        }

        let indices = self.file.span(data + at, length)?;
        self.file.count(count as usize)?;
        // The restart marker splits strips
        Ok(if bytes == 2 {
            let indices = indices.as_chunks().0.iter().map(|index| u16::from_le_bytes(*index));
            indices.filter(|index| *index != u16::MAX).max().map(u32::from)
        } else {
            let indices = indices.as_chunks().0.iter().map(|index| u32::from_le_bytes(*index));
            indices.filter(|index| *index != u32::MAX).max()
        })
    }

    /// Bytes in an index of the face set at `o`: 2 or 4, or None when the game reads its indices as garbage, or unpacks
    /// them.
    fn index_bytes(&mut self, i: u32, o: i64, count: u32, at: i64) -> Result<Option<i64>, ReadError> {
        let game = self.report.game;
        let header = self.index_size;
        // 141B0C980: the header's size wins, else the face set's, and the start is divided by it
        let mut bits = if header != 0 { header } else { self.file.u8(o + 0x18)? };
        if game.flver_plain {
            // DSR 14022D4A7: 32 bits unless the header says 16, whatever the face set says
            if bits != 32 && header != 16 {
                let message = format!(
                    "Face set {i} has {bits}-bit indices, but the header says {header}. The game only looks at the \
                     header and reads them as 32-bit, so its triangles will be garbage."
                );
                self.report.wrong("FLVER-IndexSize", o + 0x18, message);
                return Ok(None);
            }
            // 14022D47A: the count is in bytes then, and the data is unpacked first
            if self.file.u32(o)? & 0x4000_0000 != 0 {
                if at + i64::from(count) > self.data.1 {
                    let message = format!(
                        "Face set {i}'s compressed indices run past the end of the file. The mesh will be garbage, or \
                         the game will crash."
                    );
                    self.report.fatal("FLVER-IndexRange", o + 0x0C, message);
                }
                return Ok(None);
            }
        }
        // DS2 140B64110: the header's, a signed byte, whatever the face set says
        if game.flver_index_lengths {
            let own = if header != 0 { self.file.u8(o + 0x18)? } else { 0 };
            if own != 0 && own != header {
                let message = format!(
                    "Face set {i} has {own}-bit indices, but the header says {header}. The game only looks at the \
                     header, so its triangles will be garbage."
                );
                self.report.wrong("FLVER-IndexSize", o + 0x18, message);
                return Ok(None);
            }
            bits = header;
        }

        match bits {
            0..8 => {
                let message = format!("Face set {i} has index size {bits}. The game divides by it, so it will crash.");
                self.report.fatal("FLVER-IndexSize", o + 0x18, message);
                Ok(None)
            }
            16 => Ok(Some(2)),
            32 => Ok(Some(4)),
            // Anything but 16 is drawn as 32 bit
            _ => {
                let message = format!(
                    "Face set {i} has {bits}-bit indices. The game reads them as 32-bit, so its triangles will be \
                     garbage."
                );
                self.report.wrong("FLVER-IndexSize", o + 0x18, message);
                Ok(None)
            }
        }
    }

    fn check_buffer(&mut self, i: u32) -> Result<(), ReadError> {
        let game = self.report.game;
        let o = self.buffers.at(i);
        let buffer = self.buffer(i)?;
        let length = i64::from(buffer.stored_length);
        if !game.flver_plain && buffer.layout >= self.layouts.count {
            let message = format!(
                "Vertex buffer {i} uses layout {}, but there are only {}. The game will read outside the model and may \
                 crash.",
                buffer.layout, self.layouts.count
            );
            self.report.fatal("FLVER-BufferLayout", o + 4, message);
        }

        // 141B0D240: with this bit the last field is the buffer it shares, and the one before it where it starts there
        if buffer.is_shared {
            // NR 141CC6A00 looks at no bits
            if !game.flver_shared_buffers {
                let message = format!(
                    "Vertex buffer {i} is marked as sharing another one's data. {} doesn't support that, so its mesh \
                     will be garbage.",
                    game.name
                );
                self.report.wrong("FLVER-BufferShared", o, message);
            } else if buffer.at >= self.buffers.count {
                let message = format!(
                    "Vertex buffer {i} shares buffer {}, but there are only {}. The game will read outside the model \
                     and may crash.",
                    buffer.at, self.buffers.count
                );
                self.report.fatal("FLVER-BufferShared", o + 0x1C, message);
            }
            return Ok(());
        }

        let used = buffer.length();
        if i64::from(buffer.at).wrapping_add(length.max(used)) > self.data.1 {
            let message = format!(
                "Vertex buffer {i} runs past the end of the geometry block. The mesh will be garbage, or the game will \
                 crash."
            );
            self.report.fatal("FLVER-BufferRange", o + 0x1C, message);
        } else if used > length {
            let message = format!(
                "Vertex buffer {i} holds {} vertices of {} bytes, but its stored length is 0x{length:X}. Copies the \
                 game makes of it will be cut short.",
                buffer.count, buffer.stride
            );
            self.report.wrong("FLVER-BufferLength", o + 0x18, message);
        }
        Ok(())
    }

    fn buffer(&self, i: u32) -> Result<Buffer, ReadError> {
        let o = self.buffers.at(i);
        Ok(Buffer {
            layout: self.file.u32(o + 4)?,
            stride: self.file.u32(o + 8)?,
            count: self.file.u32(o + 0x0C)?,
            stored_length: self.file.u32(o + 0x18)?,
            at: self.file.u32(o + 0x1C)?,
            is_shared: self.file.u32(o)? & SHARED != 0,
        })
    }

    fn check_mesh(&mut self, i: u32, largest: &[Option<u32>]) -> Result<(), ReadError> {
        let game = self.report.game;
        let o = self.meshes.at(i);
        let material = self.file.u16(o + 4)?; // Read as 16 bits (141B0A8B0)
        if u32::from(material) >= self.materials.count {
            let message = format!(
                "Mesh {i} uses material {material}, but there are only {}. The game will read outside the model and \
                 may crash.",
                self.materials.count
            );
            self.report.fatal("FLVER-MeshMaterial", o + 4, message);
        }

        // The counts are read as 16 bits, so a larger one is cut
        let has_own_bones = self.bone_ranges.count == 0;
        let bone_count = self.file.u32(o + 0x14)?;
        let (face_sets, buffers) = (self.file.u32(o + 0x20)?, self.file.u32(o + 0x28)?);
        if has_own_bones && bone_count > 0xFFFF || face_sets > 0xFFFF || buffers > 0xFFFF {
            let message = format!(
                "Mesh {i} has more than 65,535 bones, face sets or vertex buffers. The game keeps only part of them."
            );
            self.report.wrong("FLVER-MeshCounts", o + 0x14, message);
        }

        let bones = i64::from(self.file.u32(o + 0x1C)?);
        if has_own_bones {
            self.file.span(bones, i64::from(bone_count & 0xFFFF) * 4)?;
        }

        // 0 = none. 1: minimum and maximum, 2: a third vector too (141B0A8B0)
        let bounds = i64::from(self.file.u32(o + 0x18)?);
        if game.flver_mesh_bounds && bounds != 0 {
            match self.bounds_kind {
                1 => self.file.span(bounds, 0x18)?,
                2 => self.file.span(bounds, 0x24)?,
                _ => &[],
            };
        }

        let buffer_list = Table { start: self.file.u32(o + 0x2C)?.into(), size: 4, count: buffers & 0xFFFF };
        let face_set_list = Table { start: self.file.u32(o + 0x24)?.into(), size: 4, count: face_sets & 0xFFFF };
        let vertices = self.check_mesh_buffers(i, buffer_list, bone_count)?;
        if game.flver_plain && buffer_list.count > 4 {
            let message = format!("Mesh {i} has {buffers} vertex buffers. The game has places for 4.");
            self.report.wrong("FLVER-MeshCounts", o + 0x28, message);
        }
        self.check_mesh_face_sets(i, face_set_list, vertices, largest)
    }

    /// Gives how many vertices each of the mesh's buffers has at least, or None if there are none.
    fn check_mesh_buffers(&mut self, mesh: u32, list: Table, bone_count: u32) -> Result<Option<u32>, ReadError> {
        let mut vertices: Option<u32> = None;
        for b in 0..list.count {
            let i = self.file.u32(list.at(b))?;
            if i >= self.buffers.count {
                let message = format!(
                    "Mesh {mesh} uses vertex buffer {i}, but there are only {}. The game will read outside the model \
                     and may crash.",
                    self.buffers.count
                );
                self.report.fatal("FLVER-MeshBuffer", list.at(b), message);
                continue;
            }
            let buffer = self.buffer(i)?;
            vertices = Some(vertices.map_or(buffer.count, |least| least.min(buffer.count)));
            self.check_vertex_bones(mesh, i, &buffer, bone_count)?;
        }
        Ok(vertices)
    }

    fn check_mesh_face_sets(
        &mut self,
        mesh: u32,
        list: Table,
        vertices: Option<u32>,
        largest: &[Option<u32>],
    ) -> Result<(), ReadError> {
        for s in 0..list.count {
            let set = self.file.u32(list.at(s))?;
            let Some(largest) = largest.get(set as usize) else {
                let message = format!(
                    "Mesh {mesh} uses face set {set}, but there are only {}. The game will read outside the model and \
                     may crash.",
                    self.face_sets.count
                );
                self.report.fatal("FLVER-MeshFaceSet", list.at(s), message);
                continue;
            };
            if let Some((largest, vertices)) = largest.zip(vertices).filter(|(largest, vertices)| largest >= vertices) {
                let message = format!(
                    "Mesh {mesh}'s face set {s} uses vertex {largest}, but the mesh has {vertices}. Its triangles will \
                     stretch or vanish."
                );
                self.report.wrong("FLVER-VertexIndex", self.face_sets.at(set) + 0x0C, message);
            }
        }
        Ok(())
    }

    /// Compares the bone indices in the vertices of a buffer with the bones of the mesh that uses it.
    fn check_vertex_bones(&mut self, mesh: u32, i: u32, buffer: &Buffer, bone_count: u32) -> Result<(), ReadError> {
        let at = i64::from(buffer.at);
        if buffer.layout >= self.layouts.count
            || buffer.is_shared
            || at.wrapping_add(buffer.length()) > self.data.1
            || self.bone_ranges.count != 0
        {
            return Ok(());
        }

        // Not traced in the exe (a shader does it), so a notice only
        let limit = if bone_count > 0 { bone_count } else { self.nodes.count };
        // DSR 14022E1E2 drops the rest of the mesh's bones without a word
        let game = self.report.game;
        let kept = u32::try_from(game.flver_mesh_bones).unwrap_or(0);
        let is_cut = kept > 0 && bone_count > kept;
        let limit = if is_cut { kept } else { limit };

        let members = self.members(buffer.layout)?;
        for m in 0..members.count {
            let o = members.at(m);
            let (kind, offset) = (self.file.u32(o + 8)?, self.file.u32(o + 4)?);
            let is_wide = kind == 0x18;
            let is_bones = self.file.u32(o + 0x0C)? == 2 && matches!(kind, 0x11 | 0x2F | 0x18);
            if !is_bones || i64::from(offset) + if is_wide { 8 } else { 4 } > buffer.stride.into() {
                continue;
            }

            let vertices = self.file.span(self.data.0 + at, buffer.length())?;
            self.file.count(buffer.count as usize)?;
            let (mut bad, mut largest) = (0_u32, 0);
            for vertex in vertices.chunks_exact(buffer.stride as usize) {
                let slots = &vertex[offset as usize..];
                for k in 0..4 {
                    let bone = if is_wide {
                        u16::from_le_bytes([slots[k * 2], slots[k * 2 + 1]]).into()
                    } else {
                        u32::from(slots[k])
                    };
                    if bone >= limit {
                        bad += 1;
                        largest = largest.max(bone);
                    }
                }
            }

            let o = self.buffers.at(i);
            if bad > 0 && is_cut {
                let message = format!(
                    "Mesh {mesh} has {bone_count} bones, and {} only keeps the first {kept}. {bad} bone slots of its \
                     vertices use the others (largest {largest}), so those vertices will stretch or stay behind.",
                    game.name
                );
                self.report.wrong("FLVER-MeshBones", o, message);
            } else if bad > 0 {
                let message = format!(
                    "Mesh {mesh} has {bad} bone slots past the {limit} bones it can use (largest {largest}). If they \
                     carry weight, those vertices will stretch."
                );
                self.report.notice("FLVER-VertexBone", o, message);
            }
        }
        Ok(())
    }
}

struct Buffer {
    layout: u32,
    stride: u32,
    count: u32,
    /// Bytes that its vertices take, as the file says
    stored_length: u32,
    /// Where it starts in the geometry block, or the buffer whose data it uses
    at: u32,
    is_shared: bool,
}

impl Buffer {
    /// Bytes that its vertices take, by their number and size. Below 0 when that doesn't fit into 63 bits.
    fn length(&self) -> i64 {
        i64::from(self.stride).wrapping_mul(self.count.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{testing, GameReadProfile, GameReadSeverity};
    use sb_containers::Game;

    fn model() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/flver/2001A.flver")).unwrap()
    }

    fn put(data: &mut [u8], at: usize, value: u32) {
        data[at..][..4].copy_from_slice(&value.to_le_bytes());
    }

    fn new_report() -> GameReadReport {
        GameReadReport::new("a.flver", GameReadProfile::of(Game::Er).unwrap(), "")
    }

    /// Where the first entry of a table is.
    fn first(data: &[u8], table: impl Fn(&Model) -> Table) -> usize {
        let work = Work::new(data.len());
        table(&Model::open(GameFile::new(data, &work), &mut new_report()).unwrap().unwrap()).start as usize
    }

    fn fatal_rules(data: &[u8]) -> Vec<&'static str> {
        let report = testing::read("FlverGameReader", Game::Er, "a.flver", data).unwrap().unwrap();
        report.issues.iter().filter(|issue| issue.severity == GameReadSeverity::Fatal).map(|issue| issue.rule).collect()
    }

    #[test]
    fn a_list_that_names_one_buffer_again_and_again_ends() {
        let mut data = model();
        let end = data.len();
        data.resize(end + 0xFFFF * 4, 0);
        let mesh = first(&data, |model| model.meshes);
        put(&mut data, mesh + 0x28, 0xFFFF);
        put(&mut data, mesh + 0x2C, end as u32);

        let mut report = new_report();
        let mut check = |work| Model::open(GameFile::new(&data, work), &mut report).unwrap().unwrap().check();
        let work = Work::new(data.len());
        assert_eq!(check(&work), Ok(()));
        // As if the buffer had a million vertices, which would take a while here
        let work = Work::new(data.len());
        work.take(Work::LEAST).unwrap();
        assert!(matches!(check(&work), Err(ReadError::Failed(_))));
    }

    /// C# makes a list with a place for each node first, and fails when it can't be that long.
    #[test]
    fn more_nodes_than_a_list_can_have_are_fatal() {
        let mut data = model();
        put(&mut data, 0x1C, u32::MAX);
        assert_eq!(fatal_rules(&data), ["OutOfBounds"]);
    }

    /// They fit into the length that the model says its geometry has, so only reading them shows it.
    #[test]
    fn more_indices_than_the_file_has_are_fatal() {
        let mut data = model();
        put(&mut data, 0x10, u32::MAX);
        let set = first(&data, |model| model.face_sets);
        put(&mut data, set + 8, 0x4000_0001);
        put(&mut data, set + 0xC, 0);
        assert_eq!(fatal_rules(&data), ["FLVER-DataBlock", "OutOfBounds"]);
    }
}
