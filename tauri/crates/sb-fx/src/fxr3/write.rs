use super::source::{BlockKey, Share};
use super::*;
use std::collections::HashMap;

/// Two passes: the first gives every record and block of fields its offset, in the order the game's files have them. The
/// second writes them.
pub(super) fn write(fxr: &Fxr) -> Result<Vec<u8>> {
    check(fxr)?;
    let mut layout = Layout::new(fxr);
    layout.run()?;
    if i32::try_from(layout.cursor).is_err() {
        return Err(Error::invalid_operation("The effect is too large for the format"));
    }
    let mut out = Output(vec![0; layout.cursor]);
    layout.emit(&mut out);
    Ok(out.0)
}

/// Fails for values that would be stored as others, or not at all. C# doesn't notice them. The lists of the header are left
/// out in version 4, as editors fill them in for every game.
fn check(fxr: &Fxr) -> Result<()> {
    let invalid = |what: String| Err(Error::invalid_operation(what));
    for condition in fxr.states.iter().flat_map(|state| &state.conditions) {
        if condition.operator > 0b11 || condition.unk1 > 0b11 {
            return invalid(format!(
                "A condition can't have the operator {} and unk1 {}: both go up to 3",
                condition.operator, condition.unk1
            ));
        }
    }
    let check_function = |property: &FxrProperty| match property.function {
        FxrPropertyFunction::Unknown(function) if function > 0xF => {
            invalid(format!("A property can't have the function {function}: they go up to 15"))
        }
        _ => Ok(()),
    };
    for property in fxr.all_actions().flat_map(FxrAction::properties) {
        check_function(property)?;
        for property in property.modifiers.iter().flat_map(|modifier| &modifier.properties) {
            check_function(property)?;
            if !property.modifiers.is_empty() {
                return invalid("The property of a modifier can't have modifiers".to_owned());
            }
        }
    }
    Ok(())
}

/// The contents of a block of fields.
#[derive(Clone, Copy)]
enum Block<'a> {
    Word(u32),
    Words(&'a [u32], &'a [u32]),
    Ints(&'a [i32]),
}

impl Block<'_> {
    fn len(self) -> usize {
        match self {
            Block::Word(_) => 1,
            Block::Words(first, second) => first.len() + second.len(),
            Block::Ints(list) => list.len(),
        }
    }

    fn get(self, index: usize) -> Option<u32> {
        match self {
            Block::Word(word) => (index == 0).then_some(word),
            Block::Words(first, second) => first.get(index).or_else(|| second.get(index - first.len())).copied(),
            Block::Ints(list) => list.get(index).map(|&value| value as u32),
        }
    }

    /// Whether the other block still has this one's words from the given one on.
    fn is_in(self, other: Block, word: usize) -> bool {
        word.saturating_add(self.len()) <= other.len() && (0..self.len()).all(|i| self.get(i) == other.get(word + i))
    }
}

/// The offset and count of a part of the file, as in the header.
#[derive(Clone, Copy, Default)]
struct Section {
    offset: usize,
    count: usize,
}

struct NodePlace<'a> {
    node: &'a FxrNode,
    configs: usize,
    actions: usize,
    children: usize,
}

struct ActionPlace<'a> {
    action: &'a FxrAction,
    fields: usize,
    properties: usize,
    /// The place of the first one in the layout's list.
    first_property: usize,
    section10s: usize,
    section10_values: Vec<usize>,
}

struct PropertyPlace<'a> {
    property: &'a FxrProperty,
    fields: usize,
    modifiers: usize,
    /// The place of the first one in the layout's list.
    first_modifier: usize,
}

struct ModifierPlace<'a> {
    modifier: &'a FxrModifier,
    /// None until they are placed. More than one property can have the modifier.
    fields: Option<usize>,
    properties: usize,
    /// The place of the first one in the layout's list.
    first_property: usize,
}

struct Layout<'a> {
    fxr: &'a Fxr,
    cursor: usize,

    // The records, in order
    nodes: Vec<NodePlace<'a>>,
    configs: Vec<(&'a FxrConfig, usize)>,
    actions: Vec<ActionPlace<'a>>,
    properties: Vec<PropertyPlace<'a>>,
    modifiers: Vec<ModifierPlace<'a>>,
    modifier_properties: Vec<PropertyPlace<'a>>,
    state_conditions: Vec<usize>,
    operands: Vec<[usize; 2]>,
    /// Nodes before their children. The records of nodes are in another order: the children of a node are one block.
    preorder: Vec<usize>,

    state_list: usize,
    /// In the order of the header, without the version 5 lists.
    sections: [Section; 10],
    lists: [Section; 3],
    /// Shared words count once for each record that uses them.
    field_words: usize,
    /// The offset and contents of the blocks so far.
    blocks: HashMap<BlockKey, (usize, Block<'a>)>,
    /// Words that aren't a record's own, by their offset.
    raw_words: Vec<(usize, &'a [u32])>,
    last_operand_value: Option<usize>,
}

const STATES: usize = 0;
const CONDITIONS: usize = 1;
const NODES: usize = 2;
const CONFIGS: usize = 3;
const ACTIONS: usize = 4;
const PROPERTIES: usize = 5;
const MODIFIERS: usize = 6;
const MODIFIER_PROPERTIES: usize = 7;
const SECTION10S: usize = 8;
const FIELDS: usize = 9;

impl<'a> Layout<'a> {
    fn new(fxr: &'a Fxr) -> Self {
        Self {
            fxr,
            cursor: 0,
            nodes: Vec::new(),
            configs: Vec::new(),
            actions: Vec::new(),
            properties: Vec::new(),
            modifiers: Vec::new(),
            modifier_properties: Vec::new(),
            state_conditions: Vec::new(),
            operands: Vec::new(),
            preorder: Vec::new(),
            state_list: 0,
            sections: [Section::default(); 10],
            lists: [Section::default(); 3],
            field_words: 0,
            blocks: HashMap::new(),
            raw_words: Vec::new(),
            last_operand_value: None,
        }
    }

    fn zero_when_empty(&self, kind: FxrEmptyOffsets) -> bool {
        self.fxr.zero_empty_offsets.contains(kind)
    }

    /// The offset of a list that would be at the cursor.
    fn offset_for(&self, kind: FxrEmptyOffsets, count: usize) -> usize {
        if count == 0 && self.zero_when_empty(kind) {
            0
        } else {
            self.cursor
        }
    }

    /// Like `offset_for`, but the actions of nodes always have 0 for empty lists.
    fn action_offset_for(&self, action: &FxrAction, kind: FxrEmptyOffsets, count: usize) -> usize {
        if count == 0 && action.unk03 == 0 {
            0
        } else {
            self.offset_for(kind, count)
        }
    }

    fn pad(&mut self) {
        self.cursor = self.cursor.next_multiple_of(16);
    }

    fn end_section(&mut self, index: usize, offset: usize, count: usize) {
        self.sections[index] = Section { offset, count };
        self.pad();
    }

    fn run(&mut self) -> Result<()> {
        let fxr = self.fxr;
        self.cursor = if fxr.version == FxrVersion::Sekiro { 0x90 } else { 0x70 };
        self.state_list = self.cursor;
        self.cursor += 0x10;

        let start = self.cursor;
        self.cursor += 0x10 * fxr.states.len();
        self.end_section(STATES, start, fxr.states.len());

        let start = self.cursor;
        for state in &fxr.states {
            self.state_conditions.push(self.offset_for(FxrEmptyOffsets::STATE_CONDITIONS, state.conditions.len()));
            self.cursor += 0x60 * state.conditions.len();
        }
        self.end_section(CONDITIONS, start, fxr.states.iter().map(|s| s.conditions.len()).sum());

        let start = self.cursor;
        self.add_node(&fxr.root);
        self.layout_children(0, 1)?;
        self.end_section(NODES, start, self.nodes.len());

        let ordered = self.layout_configs_and_actions();
        self.layout_properties();
        self.layout_modifiers();

        // In the order of the fields from here on
        let (start, mut count) = (self.cursor, 0);
        for &index in &ordered {
            let action = self.actions[index].action;
            let lists = action.section10s.len();
            self.actions[index].section10s = self.action_offset_for(action, FxrEmptyOffsets::ACTION_SECTION10S, lists);
            count += lists;
            self.cursor += 0x10 * lists;
        }
        self.end_section(SECTION10S, start, count);

        let start = self.cursor;
        for condition in fxr.states.iter().flat_map(|state| &state.conditions) {
            let mut offsets = [self.layout_operand(&condition.left), self.layout_operand(&condition.right)];
            // An operand without a value points at the value of the other one
            if !self.zero_when_empty(FxrEmptyOffsets::CONDITION_VALUES) {
                match (condition.left.has_value, condition.right.has_value) {
                    (false, true) => offsets[0] = offsets[1],
                    (true, false) => offsets[1] = offsets[0],
                    _ => (),
                }
            }
            self.operands.push(offsets);
        }
        for index in ordered {
            self.layout_action_fields(index);
        }
        if let Some(tail) = &fxr.source.field_tail {
            self.add_raw_words(tail);
        }
        self.end_section(FIELDS, start, self.field_words);

        if fxr.version == FxrVersion::Sekiro {
            let lists = [&fxr.sfx_references, &fxr.external_values1, &fxr.external_values2];
            for (i, list) in lists.into_iter().enumerate() {
                self.lists[i] = Section { offset: self.cursor, count: list.len() };
                self.cursor += 4 * list.len();
                self.pad();
            }
        }
        Ok(())
    }

    fn add_node(&mut self, node: &'a FxrNode) {
        self.nodes.push(NodePlace { node, configs: 0, actions: 0, children: 0 });
        self.cursor += 0x30;
    }

    fn layout_children(&mut self, index: usize, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        self.preorder.push(index);
        let children = &self.nodes[index].node.children;
        self.nodes[index].children = self.offset_for(FxrEmptyOffsets::NODE_CHILDREN, children.len());
        let first = self.nodes.len();
        for child in children {
            self.add_node(child);
        }
        for i in 0..children.len() {
            self.layout_children(first + i, depth + 1)?;
        }
        Ok(())
    }

    /// Returns the actions in the order of their fields: for each node, those of its configs come first.
    fn layout_configs_and_actions(&mut self) -> Vec<usize> {
        let preorder = std::mem::take(&mut self.preorder);
        let (start, mut count) = (self.cursor, 0);
        for &index in &preorder {
            let configs = self.nodes[index].node.configs.len();
            self.nodes[index].configs = self.offset_for(FxrEmptyOffsets::NODE_CONFIGS, configs);
            count += configs;
            self.cursor += 0x20 * configs;
        }
        self.end_section(CONFIGS, start, count);

        let start = self.cursor;
        let mut ordered = Vec::new();
        for &index in &preorder {
            let node = self.nodes[index].node;
            let first = self.actions.len();
            self.nodes[index].actions = self.add_actions(&node.actions, FxrEmptyOffsets::NODE_ACTIONS);
            let first_of_configs = self.actions.len();
            for config in &node.configs {
                let offset = self.add_actions(&config.actions, FxrEmptyOffsets::CONFIG_ACTIONS);
                self.configs.push((config, offset));
            }
            ordered.extend(first_of_configs..self.actions.len());
            ordered.extend(first..first_of_configs);
        }
        self.end_section(ACTIONS, start, self.actions.len());
        ordered
    }

    fn add_actions(&mut self, actions: &'a [FxrAction], kind: FxrEmptyOffsets) -> usize {
        let offset = self.offset_for(kind, actions.len());
        self.actions.extend(actions.iter().map(|action| ActionPlace {
            action,
            fields: 0,
            properties: 0,
            first_property: 0,
            section10s: 0,
            section10_values: Vec::new(),
        }));
        self.cursor += 0x40 * actions.len();
        offset
    }

    fn layout_properties(&mut self) {
        let start = self.cursor;
        for index in 0..self.actions.len() {
            let action = self.actions[index].action;
            let count = action.properties1.len() + action.properties2.len();
            self.actions[index].properties = self.action_offset_for(action, FxrEmptyOffsets::ACTION_PROPERTIES, count);
            self.actions[index].first_property = self.properties.len();
            self.properties.extend(action.properties().map(PropertyPlace::new));
            self.cursor += 0x28 * count;
        }
        self.end_section(PROPERTIES, start, self.properties.len());
    }

    fn layout_modifiers(&mut self) {
        let start = self.cursor;
        // The places of the properties that came from the file, by ID, and of the modifiers. A modifier that is in the
        // file twice has the last one
        let mut placed: HashMap<u64, usize> = HashMap::new();
        let mut records: HashMap<*const FxrModifier, usize> = HashMap::new();
        for index in 0..self.properties.len() {
            let property = self.properties[index].property;
            let modifiers = &property.modifiers;
            if modifiers.is_empty() {
                self.properties[index].modifiers = self
                    .inherited_modifiers(property, &placed)
                    .unwrap_or_else(|| self.offset_for(FxrEmptyOffsets::PROPERTY_MODIFIERS, 0));
            } else {
                // They may already be in the file, in this order
                let record = |i: usize| records.get(&Arc::as_ptr(&modifiers[i])).copied();
                let shared = record(0).filter(|first| (0..modifiers.len()).all(|i| record(i) == Some(first + i)));
                let first = shared.unwrap_or(self.modifiers.len());
                self.properties[index].first_modifier = first;
                self.properties[index].modifiers = start + first * 0x20;
                if shared.is_none() {
                    for modifier in modifiers {
                        records.insert(Arc::as_ptr(modifier), self.modifiers.len());
                        self.modifiers.push(ModifierPlace { modifier, fields: None, properties: 0, first_property: 0 });
                        self.cursor += 0x20;
                    }
                }
            }
            if property.source.0 != 0 {
                placed.insert(property.source.0, index);
            }
        }
        self.end_section(MODIFIERS, start, self.modifiers.len());

        let start = self.cursor;
        for index in 0..self.modifiers.len() {
            let properties = &self.modifiers[index].modifier.properties;
            self.modifiers[index].properties = self.offset_for(FxrEmptyOffsets::MODIFIER_PROPERTIES, properties.len());
            self.modifiers[index].first_property = self.modifier_properties.len();
            self.modifier_properties.extend(properties.iter().map(PropertyPlace::new));
            self.cursor += 0x18 * properties.len();
        }
        self.end_section(MODIFIER_PROPERTIES, start, self.modifier_properties.len());
    }

    /// The offset a property without modifiers has in common with an earlier one: the one it shares its fields with, as
    /// they were one object, or one it points at for no known reason.
    fn inherited_modifiers(&self, property: &FxrProperty, placed: &HashMap<u64, usize>) -> Option<usize> {
        let source = &self.fxr.source;
        let find = |id: &u64| placed.get(id).map(|&index| &self.properties[index]);
        if let Some(Share::Shared { owner: BlockKey::Record(owner), word, .. }) =
            source.shares.get(&BlockKey::Record(property.source.0))
        {
            if let Some(owner) = find(owner).filter(|owner| owner.property.modifiers.is_empty()) {
                if Block::Words(&property.fields, &[]).is_in(Block::Words(&owner.property.fields, &[]), *word) {
                    return Some(owner.modifiers);
                }
            }
        }
        let alias = find(source.modifier_aliases.get(&property.source.0)?)?;
        (!alias.property.modifiers.is_empty()).then_some(alias.modifiers)
    }

    fn layout_operand(&mut self, operand: &FxrOperand) -> usize {
        if operand.has_value {
            let offset = self.allocate(BlockKey::Record(operand.source.0), Block::Word(operand.raw_value));
            self.last_operand_value = Some(offset);
            return offset;
        }
        if self.zero_when_empty(FxrEmptyOffsets::CONDITION_VALUES) {
            0
        } else {
            self.last_operand_value.unwrap_or(self.cursor)
        }
    }

    fn layout_action_fields(&mut self, index: usize) {
        let ActionPlace { action, first_property, .. } = self.actions[index];
        let block = Block::Words(&action.fields1, &action.fields2);
        self.actions[index].fields = if block.len() == 0 {
            self.action_offset_for(action, FxrEmptyOffsets::ACTION_FIELDS, 0)
        } else {
            self.allocate(BlockKey::Record(action.source.0), block)
        };

        let s10_first = self.fxr.s10_values_before_properties();
        if s10_first {
            self.actions[index].section10_values = self.layout_section10_values(action);
        }
        for i in first_property..first_property + action.properties().count() {
            let PropertyPlace { property, first_modifier, .. } = self.properties[i];
            self.properties[i].fields = self.layout_property_fields(property);
            for j in first_modifier..first_modifier + property.modifiers.len() {
                self.layout_modifier_fields(j);
            }
        }
        if !s10_first {
            self.actions[index].section10_values = self.layout_section10_values(action);
        }
    }

    fn layout_section10_values(&mut self, action: &'a FxrAction) -> Vec<usize> {
        let lists = action.section10s.iter().enumerate();
        lists
            .map(|(i, list)| {
                if list.is_empty() {
                    self.offset_for(FxrEmptyOffsets::SECTION10_VALUES, 0)
                } else {
                    self.allocate(BlockKey::Section10(action.source.0, i), Block::Ints(list))
                }
            })
            .collect()
    }

    fn layout_modifier_fields(&mut self, index: usize) {
        let ModifierPlace { modifier, fields, first_property, .. } = self.modifiers[index];
        if fields.is_some() {
            return;
        }
        self.modifiers[index].fields =
            Some(self.layout_fields(modifier.source, &modifier.fields, FxrEmptyOffsets::MODIFIER_FIELDS));
        for (i, property) in modifier.properties.iter().enumerate() {
            self.modifier_properties[first_property + i].fields = self.layout_property_fields(property);
        }
    }

    fn layout_property_fields(&mut self, property: &'a FxrProperty) -> usize {
        self.layout_fields(property.source, &property.fields, FxrEmptyOffsets::PROPERTY_FIELDS)
    }

    fn layout_fields(&mut self, source: SourceId, fields: &'a [u32], kind: FxrEmptyOffsets) -> usize {
        if !fields.is_empty() {
            return self.allocate(BlockKey::Record(source.0), Block::Words(fields, &[]));
        }
        let offset = self.offset_for(kind, 0);
        if let Some(words) = self.fxr.source.reserved.get(&source.0) {
            self.add_raw_words(words);
        }
        offset
    }

    /// Gives a block that isn't empty the next place, and returns the offset for its record: another one if the block is
    /// still shared.
    fn allocate(&mut self, key: BlockKey, block: Block<'a>) -> usize {
        let share = self.fxr.source.shares.get(&key);
        if let Some(Share::Gap(words)) = share {
            self.add_raw_words(words);
        }
        self.field_words += block.len();
        let own = self.cursor;
        self.cursor += 4 * block.len();

        let mut offset = own;
        if let Some(Share::Shared { owner, word, copy }) = share {
            if let Some(&(start, contents)) = self.blocks.get(owner) {
                if block.is_in(contents, *word) {
                    offset = start + word * 4;
                    // The block can be shorter than it was. All of the copy would overwrite what comes after it
                    self.raw_words.push((own, &copy[..copy.len().min(block.len())]));
                }
            }
        }
        if !key.is_new() {
            self.blocks.insert(key, (offset, block));
        }
        offset
    }

    fn add_raw_words(&mut self, words: &'a [u32]) {
        self.raw_words.push((self.cursor, words));
        self.cursor += 4 * words.len();
        self.field_words += words.len();
    }

    fn emit(&self, out: &mut Output) {
        let fxr = self.fxr;
        out.i32(0x00, MAGIC);
        out.i16(0x04, fxr.minor);
        out.i16(0x06, fxr.version as i16);
        out.i32(0x08, 1);
        out.i32(0x0C, fxr.id);
        out.size(0x10, self.state_list);
        out.i32(0x14, 1);
        for (i, section) in self.sections.iter().enumerate() {
            out.section(0x18 + i * 8, *section);
        }
        out.i32(0x68, 1);
        if fxr.version == FxrVersion::Sekiro {
            let lists = [&fxr.sfx_references, &fxr.external_values1, &fxr.external_values2];
            for (i, (section, list)) in self.lists.iter().zip(lists).enumerate() {
                out.section(0x70 + i * 8, *section);
                out.block(section.offset, Block::Ints(list));
            }
        }

        out.size(self.state_list + 4, fxr.states.len());
        out.offset(self.state_list + 8, self.sections[STATES].offset);
        for (offset, (state, conditions)) in
            self.records(STATES, 0x10).zip(fxr.states.iter().zip(&self.state_conditions))
        {
            out.size(offset + 4, state.conditions.len());
            out.offset(offset + 8, *conditions);
        }

        let conditions = fxr.states.iter().flat_map(|state| &state.conditions).zip(&self.operands);
        for (offset, (condition, values)) in self.records(CONDITIONS, 0x60).zip(conditions) {
            out.i16(offset, i16::from(condition.operator & 0b11 | (condition.unk1 & 0b11) << 2));
            out.u8(offset + 3, 1);
            out.i32(offset + 8, condition.target_state);
            out.operand(offset + 0x10, &condition.left, values[0]);
            out.operand(offset + 0x38, &condition.right, values[1]);
        }

        for (offset, place) in self.records(NODES, 0x30).zip(&self.nodes) {
            out.i16(offset, place.node.r#type);
            out.u8(offset + 3, 1);
            out.size(offset + 8, place.node.configs.len());
            out.size(offset + 12, place.node.actions.len());
            out.size(offset + 16, place.node.children.len());
            out.offset(offset + 0x18, place.configs);
            out.offset(offset + 0x20, place.actions);
            out.offset(offset + 0x28, place.children);
        }

        for (offset, (config, actions)) in self.records(CONFIGS, 0x20).zip(&self.configs) {
            out.i16(offset, config.r#type);
            out.u8(offset + 3, 1);
            out.size(offset + 12, config.actions.len());
            out.offset(offset + 0x18, *actions);
        }

        for (offset, place) in self.records(ACTIONS, 0x40).zip(&self.actions) {
            out.action(offset, place);
        }

        for (offset, place) in self.records(PROPERTIES, 0x28).zip(&self.properties) {
            out.property(offset, place);
            out.offset(offset + 0x18, place.modifiers);
            out.size(offset + 0x20, place.property.modifiers.len());
        }

        for (offset, place) in self.records(MODIFIERS, 0x20).zip(&self.modifiers) {
            let fields = place.fields.unwrap_or(0);
            out.u16(offset, place.modifier.type_enum_a);
            out.u8(offset + 3, 1);
            out.i32(offset + 4, place.modifier.type_enum_b);
            out.size(offset + 8, place.modifier.fields.len());
            out.size(offset + 12, place.modifier.properties.len());
            out.offset(offset + 0x10, fields);
            out.offset(offset + 0x18, place.properties);
            out.block(fields, Block::Words(&place.modifier.fields, &[]));
        }

        for (offset, place) in self.records(MODIFIER_PROPERTIES, 0x18).zip(&self.modifier_properties) {
            out.property(offset, place);
        }

        // Last, as they can differ from what the records say
        for (offset, words) in &self.raw_words {
            out.block(*offset, Block::Words(words, &[]));
        }
    }

    /// The offsets of a section's records.
    fn records(&self, section: usize, size: usize) -> impl Iterator<Item = usize> {
        let start = self.sections[section].offset;
        (0..).map(move |i| start + i * size)
    }
}

impl<'a> PropertyPlace<'a> {
    fn new(property: &'a FxrProperty) -> Self {
        Self { property, fields: 0, modifiers: 0, first_modifier: 0 }
    }
}

/// The file, in its final size. Everything written was given its place before.
struct Output(Vec<u8>);

impl Output {
    fn put<const N: usize>(&mut self, offset: usize, bytes: [u8; N]) {
        if let Some(place) = self.0.get_mut(offset..offset + N) {
            place.copy_from_slice(&bytes);
        }
    }

    fn u8(&mut self, offset: usize, value: u8) {
        self.put(offset, [value]);
    }

    fn i16(&mut self, offset: usize, value: i16) {
        self.put(offset, value.to_le_bytes());
    }

    fn u16(&mut self, offset: usize, value: u16) {
        self.put(offset, value.to_le_bytes());
    }

    fn i32(&mut self, offset: usize, value: i32) {
        self.put(offset, value.to_le_bytes());
    }

    /// A count or an offset. Both fit, as the whole file does.
    fn size(&mut self, offset: usize, value: usize) {
        self.i32(offset, value as i32);
    }

    fn offset(&mut self, offset: usize, value: usize) {
        self.put(offset, (value as i64).to_le_bytes());
    }

    fn section(&mut self, offset: usize, section: Section) {
        self.size(offset, section.offset);
        self.size(offset + 4, section.count);
    }

    fn block(&mut self, offset: usize, block: Block) {
        for i in 0..block.len() {
            self.put(offset + i * 4, block.get(i).unwrap_or(0).to_le_bytes());
        }
    }

    fn operand(&mut self, offset: usize, operand: &FxrOperand, value: usize) {
        self.i16(offset, operand.r#type);
        self.u8(offset + 3, 1);
        self.i32(offset + 8, operand.has_value.into());
        self.offset(offset + 0x10, value);
        if operand.has_value {
            self.block(value, Block::Word(operand.raw_value));
        }
    }

    fn action(&mut self, offset: usize, place: &ActionPlace) {
        let action = place.action;
        self.i16(offset, action.r#type);
        self.u8(offset + 2, action.unk02);
        self.u8(offset + 3, action.unk03);
        self.i32(offset + 4, action.unk04);
        self.size(offset + 8, action.fields1.len());
        self.size(offset + 12, action.section10s.len());
        self.size(offset + 16, action.properties1.len());
        self.size(offset + 20, action.fields2.len());
        self.size(offset + 28, action.properties2.len());
        self.offset(offset + 0x20, place.fields);
        self.offset(offset + 0x28, place.section10s);
        self.offset(offset + 0x30, place.properties);
        self.block(place.fields, Block::Words(&action.fields1, &action.fields2));
        for (i, (list, values)) in action.section10s.iter().zip(&place.section10_values).enumerate() {
            let entry = place.section10s + i * 0x10;
            self.offset(entry, *values);
            self.size(entry + 8, list.len());
            self.block(*values, Block::Ints(list));
        }
    }

    /// The part that the properties of actions and of modifiers have in common.
    fn property(&mut self, offset: usize, place: &PropertyPlace) {
        let property = place.property;
        self.u16(offset, property.type_enum_a());
        self.u8(offset + 3, 1);
        self.i32(offset + 4, property.type_enum_b);
        self.size(offset + 8, property.fields.len());
        self.offset(offset + 0x10, place.fields);
        self.block(place.fields, Block::Words(&property.fields, &[]));
    }
}
