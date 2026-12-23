//! The .metaparam file that lies beside a game's shader in its .shaderbdle. It describes the shader's textures, of which
//! only the UV group is read here: that is what `<game>_TextureGroups.json` is made from.

use std::collections::BTreeMap;

use super::names::texture_slot;

const FIRST_ENTRY_OFFSET: usize = 0x98;
const ENTRY_SIZE: usize = 0x30;
const GROUP_NAME_OFFSET: usize = 0x18;

/// The UV group of each texture slot (the N of `Texture2D_N`) that has one. `MaterialMetaparam.ReadTextureGroups`.
pub fn read_texture_groups(data: &[u8]) -> BTreeMap<i32, String> {
    let mut groups = BTreeMap::new();
    // The strings come straight after the entries, starting with the name of the first
    let Some(strings) = read_offset(data, FIRST_ENTRY_OFFSET) else {
        return groups;
    };
    let strings = strings.min(data.len());
    let in_strings = |offset: &usize| (strings..data.len()).contains(offset);

    let mut entry = FIRST_ENTRY_OFFSET;
    while entry + ENTRY_SIZE <= strings {
        // Textures are followed by entries for other things, which aren't laid out the same
        let Some(name) = read_offset(data, entry).filter(in_strings) else {
            break;
        };
        let slot = texture_slot(&read_string(data, name)).map(|(slot, _)| slot);
        let group = read_offset(data, entry + GROUP_NAME_OFFSET).filter(in_strings);
        if let (Some(slot), Some(group)) = (slot, group) {
            let group = read_string(data, group);
            if !group.is_empty() {
                groups.insert(slot, group);
            }
        }
        entry += ENTRY_SIZE;
    }
    groups
}

/// `None` for a negative one, which isn't in the file either.
fn read_offset(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..)?.first_chunk()?;
    usize::try_from(i64::from_le_bytes(*bytes)).ok()
}

/// UTF-16 up to a null character or the end.
fn read_string(data: &[u8], offset: usize) -> String {
    let units = data.get(offset..).unwrap_or_default().as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
    let units: Vec<_> = units.take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units)
}
