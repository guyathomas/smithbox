use super::{EntryField, Field, Material};

/// The key a MATBIN has for a text: of the material for its source path, of a param for its name, of a sampler for its
/// type. It is the Adler-32 of the text in UTF-16, without an end.
pub fn key_of(text: &str) -> u32 {
    let (mut a, mut b) = (1, 0);
    for byte in text.encode_utf16().flat_map(u16::to_le_bytes) {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

impl Material {
    /// The key in a field and the one that the text beside it asks for. `None` for what isn't a key.
    pub fn keys(&self, key: Field) -> Option<(u32, u32)> {
        match (self, key) {
            (Self::Matbin(matbin), Field::Key) => Some((matbin.key, key_of(&matbin.source_path))),
            (_, Field::Entry(list, index, EntryField::Key)) => self.entry(list, index)?.keys(),
            _ => None,
        }
    }
}
