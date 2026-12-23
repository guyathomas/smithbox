use super::source::{BlockKey, Share};
use super::*;
use std::collections::HashMap;

/// Records in the order their fields are in: every block takes the next place, and one whose record points somewhere else
/// is shared.
struct FileReader<'a> {
    data: &'a [u8],
    minor: i16,
    /// What offsets have added to them. The file can hold them as they were in memory.
    memory_offset: i64,
    /// How often an empty list of each kind has offset 0, and how often not.
    empty_lists: [(u32, u32); 14],
    /// The places so far, which are in order and don't overlap.
    claims: Vec<Claim>,
    field_cursor: i64,
    counted_words: i32,
    modifiers: HashMap<i64, Arc<FxrModifier>>,
    property_by_modifiers: HashMap<i64, u64>,
    empty_modifier_offsets: Vec<(u64, i64)>,
    /// The last property or modifier without fields since the last block. Unused words before the next one are its.
    pending_empty: Option<u64>,
    source: FxrSource,
    /// How many more bytes of records may be read. Damaged files can hold the same ones over and over.
    budget: usize,
}

struct Claim {
    start: i64,
    end: i64,
    owner: BlockKey,
}

pub(super) fn read(data: &[u8]) -> Result<Fxr> {
    FileReader {
        data,
        minor: 0,
        memory_offset: 0,
        empty_lists: [(0, 0); 14],
        claims: Vec::new(),
        field_cursor: -1,
        counted_words: 0,
        modifiers: HashMap::new(),
        property_by_modifiers: HashMap::new(),
        empty_modifier_offsets: Vec::new(),
        pending_empty: None,
        source: FxrSource::default(),
        budget: data.len().saturating_mul(8).saturating_add(0x10000),
    }
    .read()
}

macro_rules! get {
    ($name:ident, $type:ty) => {
        fn $name(&self, offset: i64) -> Result<$type> {
            Ok(<$type>::from_le_bytes(self.bytes(offset)?))
        }
    };
}

/// The offset of a record in a list. Damaged files can have offsets close to the limits.
fn nth(start: i64, index: i32, size: i64) -> i64 {
    start.wrapping_add(i64::from(index) * size)
}

impl<'a> FileReader<'a> {
    get!(i16, i16);
    get!(u16, u16);
    get!(i32, i32);
    get!(i64, i64);

    /// Like C#, only looks at the lower half of the offset.
    fn bytes<const N: usize>(&self, offset: i64) -> Result<[u8; N]> {
        usize::try_from(offset as i32)
            .ok()
            .and_then(|start| self.data.get(start..)?.first_chunk())
            .copied()
            .ok_or(Error::OutOfBounds { offset, size: N, length: self.data.len() })
    }

    fn u8(&self, offset: i64) -> Result<u8> {
        let byte = usize::try_from(offset).ok().and_then(|i| self.data.get(i));
        byte.copied().ok_or(Error::OutOfBounds { offset, size: 1, length: self.data.len() })
    }

    /// An offset in the file.
    fn offset(&self, offset: i64) -> Result<i64> {
        let value = self.i64(offset)?;
        Ok(if value == 0 { 0 } else { value.wrapping_sub(self.memory_offset) })
    }

    fn charge(&mut self, size: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(size)
            .ok_or_else(|| Error::invalid_data("The effect's records overlap too much for the size of the file"))?;
        Ok(())
    }

    fn words(&mut self, offset: i64, count: i32) -> Result<Vec<u32>> {
        let count = usize::try_from(count).map_err(|_| Error::invalid_data(format!("Negative count: {count}")))?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let bytes = usize::try_from(offset as i32).ok().zip(count.checked_mul(4)).and_then(|(start, size)| {
            let end = start.checked_add(size)?;
            self.data.get(start..end)
        });
        let Some(bytes) = bytes else {
            return Err(Error::OutOfBounds { offset, size: count.saturating_mul(4), length: self.data.len() });
        };
        let words = bytes.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
        self.charge(count * 4)?;
        Ok(words)
    }

    fn ints(&mut self, offset: i64, count: i32) -> Result<Vec<i32>> {
        Ok(self.words(offset, count)?.into_iter().map(|word| word as i32).collect())
    }

    /// Notes which offset an empty list has.
    fn empty(&mut self, kind: FxrEmptyOffsets, offset: i64) -> Result<()> {
        let is_zero = self.i64(offset)? == 0;
        let counts = &mut self.empty_lists[kind.0.trailing_zeros() as usize];
        if is_zero {
            counts.0 += 1;
        } else {
            counts.1 += 1;
        }
        Ok(())
    }

    /// Finds out how the block of a record is stored.
    fn claim(&mut self, owner: BlockKey, offset: i64, count: i32, can_be_reserved: bool) -> Result<()> {
        if count == 0 {
            if let (BlockKey::Record(id), true) = (owner, can_be_reserved) {
                self.pending_empty = Some(id);
            }
            return Ok(());
        }
        if self.field_cursor < 0 {
            self.field_cursor = self.i32(0x60)?.into();
        }
        let size = i64::from(count) * 4;
        let end = offset.wrapping_add(size);
        self.counted_words = self.counted_words.wrapping_add(count);

        if offset == self.field_cursor {
            self.claims.push(Claim { start: offset, end, owner });
            self.field_cursor = end;
            self.pending_empty = None;
            return Ok(());
        }

        // Inside of an earlier block
        let index = self.claims.partition_point(|claim| claim.start <= offset);
        if let Some(claim) = index.checked_sub(1).map(|i| &self.claims[i]).filter(|claim| end <= claim.end) {
            let (first, word) = (claim.owner, ((offset - claim.start) / 4) as usize);
            let copy = self.words(self.field_cursor, count)?;
            self.source.shares.insert(owner, Share::Shared { owner: first, word, copy });
            let start = self.field_cursor;
            self.field_cursor = start.wrapping_add(size);
            self.claims.push(Claim { start, end: self.field_cursor, owner });
            self.pending_empty = None;
            return Ok(());
        }

        // Past the next place: nothing points at what is between
        let gap = offset.wrapping_sub(self.field_cursor);
        if offset > self.field_cursor && gap % 4 == 0 {
            let words = self.words(self.field_cursor, (gap / 4) as i32)?;
            self.counted_words = self.counted_words.wrapping_add((gap / 4) as i32);
            self.claims.push(Claim { start: offset, end, owner });
            self.field_cursor = end;
            if let Some(words) = self.give_reserved(words) {
                self.source.shares.insert(owner, Share::Gap(words));
            }
        }
        Ok(())
    }

    /// Gives unused words to the pending property or modifier. Returns them if there is none.
    fn give_reserved(&mut self, words: Vec<u32>) -> Option<Vec<u32>> {
        match self.pending_empty.take() {
            Some(id) => {
                self.source.reserved.insert(id, words);
                None
            }
            None => Some(words),
        }
    }

    fn read(mut self) -> Result<Fxr> {
        if self.i32(0)? != MAGIC {
            return Err(Error::invalid_data("Not an FXR file"));
        }
        self.minor = self.i16(4)?;
        let version = match self.i16(6)? {
            4 => FxrVersion::DarkSouls3,
            5 => FxrVersion::Sekiro,
            version => return Err(Error::invalid_data(format!("Unsupported FXR version {version}"))),
        };
        let id = self.i32(0xC)?;

        let state_list = i64::from(self.i32(0x10)?);
        let states_offset = i64::from(self.i32(0x18)?);
        let state_count = self.i32(state_list + 4)?;
        self.memory_offset = self.i64(state_list + 8)?.wrapping_sub(states_offset);

        let mut states = Vec::new();
        for i in 0..state_count {
            let state = nth(states_offset, i, 0x10);
            let count = self.i32(state + 4)?;
            if count == 0 {
                self.empty(FxrEmptyOffsets::STATE_CONDITIONS, state + 8)?;
            }
            self.charge(0x10)?;
            let offset = self.offset(state + 8)?;
            let conditions = (0..count).map(|c| self.read_condition(nth(offset, c, 0x60))).collect::<Result<_>>()?;
            states.push(FxrState { conditions });
        }

        let root_offset = self.i32(0x28)?.into();
        let root = self.read_node(root_offset, 1)?;

        for (id, offset) in &self.empty_modifier_offsets {
            if let Some(&target) = self.property_by_modifiers.get(offset) {
                self.source.modifier_aliases.insert(*id, target);
            }
        }

        let mut lists = [Vec::new(), Vec::new(), Vec::new()];
        if version == FxrVersion::Sekiro {
            for (list, header) in lists.iter_mut().zip([0x70, 0x78, 0x80]) {
                let (offset, count) = (self.i32(header)?, self.i32(header + 4)?);
                *list = self.ints(offset.into(), count)?;
            }
        }
        let [sfx_references, external_values1, external_values2] = lists;

        let words = self.i32(0x64)?;
        if words > self.counted_words && self.field_cursor >= 0 {
            let tail = self.words(self.field_cursor, words.wrapping_sub(self.counted_words))?;
            self.source.field_tail = self.give_reserved(tail);
        }

        let mut zero_empty_offsets = FxrEmptyOffsets::NONE;
        for (i, (zeros, others)) in self.empty_lists.iter().enumerate() {
            if zeros >= others {
                zero_empty_offsets = zero_empty_offsets.with(FxrEmptyOffsets(1 << i));
            }
        }

        Ok(Fxr {
            minor: self.minor,
            version,
            id,
            states,
            component_bounds_from_last: detect_component_bounds(&root)?,
            root,
            sfx_references,
            external_values1,
            external_values2,
            zero_empty_offsets,
            source: self.source,
        })
    }

    fn read_condition(&mut self, offset: i64) -> Result<FxrStateCondition> {
        self.charge(0x60)?;
        let bits = self.i16(offset)?;
        Ok(FxrStateCondition {
            operator: (bits & 0b11) as u8,
            unk1: ((bits >> 2) & 0b11) as u8,
            target_state: self.i32(offset.wrapping_add(8))?,
            left: self.read_operand(offset.wrapping_add(0x10))?,
            right: self.read_operand(offset.wrapping_add(0x38))?,
        })
    }

    fn read_operand(&mut self, offset: i64) -> Result<FxrOperand> {
        let mut operand = FxrOperand {
            r#type: self.i16(offset)?,
            has_value: self.i32(offset.wrapping_add(8))? != 0,
            raw_value: 0,
            source: SourceId::next(),
        };
        if operand.has_value {
            let value = self.offset(offset.wrapping_add(0x10))?;
            operand.raw_value = self.i32(value)? as u32;
            self.claim(BlockKey::Record(operand.source.0), value, 1, false)?;
        } else {
            self.empty(FxrEmptyOffsets::CONDITION_VALUES, offset.wrapping_add(0x10))?;
        }
        Ok(operand)
    }

    fn read_node(&mut self, offset: i64, depth: usize) -> Result<FxrNode> {
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        let (mut node, children, count) = self.read_node_record(offset)?;
        for i in 0..count {
            let child = self.read_node(nth(children, i, 0x30), depth + 1)?;
            node.children.push(child);
        }
        Ok(node)
    }

    /// Reads a node without its children, whose offset and count it returns. Not in `read_node`, which needs a lot of
    /// stack for deep nodes otherwise.
    #[inline(never)]
    fn read_node_record(&mut self, offset: i64) -> Result<(FxrNode, i64, i32)> {
        self.charge(0x30)?;
        let at = |field: i64| offset.wrapping_add(field);
        let mut node = FxrNode { r#type: self.i16(offset)?, ..FxrNode::default() };
        let (config_count, action_count, child_count) = (self.i32(at(8))?, self.i32(at(12))?, self.i32(at(16))?);
        if config_count == 0 {
            self.empty(FxrEmptyOffsets::NODE_CONFIGS, at(0x18))?;
        }
        if action_count == 0 {
            self.empty(FxrEmptyOffsets::NODE_ACTIONS, at(0x20))?;
        }
        if child_count == 0 {
            self.empty(FxrEmptyOffsets::NODE_CHILDREN, at(0x28))?;
        }

        let (configs, actions, children) = (self.offset(at(0x18))?, self.offset(at(0x20))?, self.offset(at(0x28))?);
        for i in 0..config_count {
            let config = nth(configs, i, 0x20);
            self.charge(0x20)?;
            let r#type = self.i16(config)?;
            let count = self.i32(config.wrapping_add(12))?;
            if count == 0 {
                self.empty(FxrEmptyOffsets::CONFIG_ACTIONS, config.wrapping_add(0x18))?;
            }
            let offset = self.offset(config.wrapping_add(0x18))?;
            let actions = (0..count).map(|j| self.read_action(nth(offset, j, 0x40))).collect::<Result<_>>()?;
            node.configs.push(FxrConfig { r#type, actions });
        }
        for i in 0..action_count {
            node.actions.push(self.read_action(nth(actions, i, 0x40))?);
        }
        Ok((node, children, child_count))
    }

    fn read_action(&mut self, offset: i64) -> Result<FxrAction> {
        self.charge(0x40)?;
        let at = |field: i64| offset.wrapping_add(field);
        let mut action = FxrAction {
            r#type: self.i16(offset)?,
            unk02: self.u8(at(2))?,
            unk03: self.u8(at(3))?,
            unk04: self.i32(at(4))?,
            source: SourceId::next(),
            ..FxrAction::default()
        };
        let (fields1, section10s, properties1) = (self.i32(at(8))?, self.i32(at(12))?, self.i32(at(16))?);
        let (fields2, properties2) = (self.i32(at(20))?, self.i32(at(28))?);

        // The actions of nodes always have 0
        if action.unk03 != 0 {
            if fields1.wrapping_add(fields2) == 0 {
                self.empty(FxrEmptyOffsets::ACTION_FIELDS, at(0x20))?;
            }
            if section10s == 0 {
                self.empty(FxrEmptyOffsets::ACTION_SECTION10S, at(0x28))?;
            }
            if properties1.wrapping_add(properties2) == 0 {
                self.empty(FxrEmptyOffsets::ACTION_PROPERTIES, at(0x30))?;
            }
        }

        let (fields, s10, properties) = (self.offset(at(0x20))?, self.offset(at(0x28))?, self.offset(at(0x30))?);
        action.fields1 = self.words(fields, fields1)?;
        action.fields2 = self.words(nth(fields, fields1, 4), fields2)?;
        self.claim(BlockKey::Record(action.source.0), fields, fields1.wrapping_add(fields2), false)?;

        let s10_first = self.minor == 1;
        if s10_first {
            self.read_section10s(&mut action, s10, section10s)?;
        }
        for i in 0..properties1 {
            action.properties1.push(self.read_property(nth(properties, i, 0x28), true)?);
        }
        for i in 0..properties2 {
            action.properties2.push(self.read_property(nth(properties, properties1.wrapping_add(i), 0x28), true)?);
        }
        if !s10_first {
            self.read_section10s(&mut action, s10, section10s)?;
        }
        Ok(action)
    }

    fn read_section10s(&mut self, action: &mut FxrAction, offset: i64, count: i32) -> Result<()> {
        for i in 0..count {
            let entry = nth(offset, i, 0x10);
            self.charge(0x10)?;
            let count = self.i32(entry.wrapping_add(8))?;
            if count == 0 {
                self.empty(FxrEmptyOffsets::SECTION10_VALUES, entry)?;
            }
            let values = self.offset(entry)?;
            let list = self.ints(values, count)?;
            self.claim(BlockKey::Section10(action.source.0, action.section10s.len()), values, count, false)?;
            action.section10s.push(list);
        }
        Ok(())
    }

    /// The properties of modifiers are stored without modifiers of their own.
    fn read_property(&mut self, offset: i64, has_modifiers: bool) -> Result<FxrProperty> {
        self.charge(if has_modifiers { 0x28 } else { 0x18 })?;
        let at = |field: i64| offset.wrapping_add(field);
        let bits = self.u16(offset)?;
        let mut property = FxrProperty {
            value_type: FxrValueType::from_bits(bits),
            function: FxrPropertyFunction::from(((bits >> 4) & 0xF) as u8),
            r#loop: (bits >> 12) & 1 != 0,
            type_enum_b: self.i32(at(4))?,
            source: SourceId::next(),
            ..FxrProperty::default()
        };
        let field_count = self.i32(at(8))?;
        if field_count == 0 {
            self.empty(FxrEmptyOffsets::PROPERTY_FIELDS, at(0x10))?;
        }
        let fields = self.offset(at(0x10))?;
        property.fields = self.words(fields, field_count)?;
        self.claim(BlockKey::Record(property.source.0), fields, field_count, true)?;

        if has_modifiers {
            let count = self.i32(at(0x20))?;
            let modifiers = self.offset(at(0x18))?;
            if count == 0 {
                self.empty(FxrEmptyOffsets::PROPERTY_MODIFIERS, at(0x18))?;
                self.empty_modifier_offsets.push((property.source.0, modifiers));
            } else {
                self.property_by_modifiers.entry(modifiers).or_insert(property.source.0);
            }
            for i in 0..count {
                self.charge(0x10)?;
                let offset = nth(modifiers, i, 0x20);
                let modifier = match self.modifiers.get(&offset) {
                    Some(modifier) => Arc::clone(modifier),
                    None => {
                        let modifier = Arc::new(self.read_modifier(offset)?);
                        self.modifiers.insert(offset, Arc::clone(&modifier));
                        modifier
                    }
                };
                property.modifiers.push(modifier);
            }
        }
        Ok(property)
    }

    fn read_modifier(&mut self, offset: i64) -> Result<FxrModifier> {
        self.charge(0x20)?;
        let at = |field: i64| offset.wrapping_add(field);
        let mut modifier = FxrModifier {
            type_enum_a: self.u16(offset)?,
            type_enum_b: self.i32(at(4))?,
            source: SourceId::next(),
            ..FxrModifier::default()
        };
        let (field_count, property_count) = (self.i32(at(8))?, self.i32(at(12))?);
        if field_count == 0 {
            self.empty(FxrEmptyOffsets::MODIFIER_FIELDS, at(0x10))?;
        }
        if property_count == 0 {
            self.empty(FxrEmptyOffsets::MODIFIER_PROPERTIES, at(0x18))?;
        }
        let fields = self.offset(at(0x10))?;
        modifier.fields = self.words(fields, field_count)?;
        self.claim(BlockKey::Record(modifier.source.0), fields, field_count, true)?;
        let properties = self.offset(at(0x18))?;
        for i in 0..property_count {
            modifier.properties.push(self.read_property(nth(properties, i, 0x18), false)?);
        }
        Ok(modifier)
    }
}

/// Which bounds most of the ComponentHermite properties have, or the last value if it can't be told.
fn detect_component_bounds(root: &FxrNode) -> Result<bool> {
    let (mut from_last, mut from_all) = (0, 0);
    for property in root.walk().flat_map(FxrNode::all_actions).flat_map(FxrAction::properties) {
        if property.function != FxrPropertyFunction::ComponentHermite {
            continue;
        }
        let mut curve = FxrCurve::decode(property)?;
        let (min, max) = (curve.min.clone(), curve.max.clone());
        let mut matches = |from_last| {
            curve.component_bounds_from_last = from_last;
            curve.compute_bounds();
            curve::same_option(&curve.min, &min) && curve::same_option(&curve.max, &max)
        };
        match (matches(true), matches(false)) {
            (true, false) => from_last += 1,
            (false, true) => from_all += 1,
            _ => (),
        }
    }
    Ok(from_last >= from_all)
}
