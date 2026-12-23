use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

const HEADER_SIZE: usize = 3;
const PIECE_SIZE: usize = 8;

/// The break data of a breakable object or asset. The number of pieces is fixed for each model, but the records differ
/// between its instances, so they are baked for each placement (most likely the poses the pieces come to rest in).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakPieces {
    /// Unknown; 1 in every file except some DeS objects, which use 2. At most 7.
    pub r#type: u8,
    /// One record per piece of the model. Each packs several small signed fields of unknown meaning.
    pub pieces: Vec<u64>,
}

impl Default for BreakPieces {
    fn default() -> Self {
        Self { r#type: 1, pieces: Vec::new() }
    }
}

impl BreakPieces {
    /// The most pieces a block can hold, limited by its 13-bit length.
    pub const MAX_PIECES: usize = (0x1FFF - HEADER_SIZE) / PIECE_SIZE;

    /// The number of bytes this takes in a file.
    pub(crate) fn size(&self) -> usize {
        HEADER_SIZE + self.pieces.len() * PIECE_SIZE
    }

    // The block starts with a 3-bit type and a 13-bit block length (including this header), packed as C bitfields: from
    // the low bit of the first byte in little-endian files, and from its high bit in big-endian ones. The low 8 bits of
    // the length always fill the second byte. The piece count follows as a byte, so models with more than 255 pieces store
    // only its low 8 bits, and the length is what gives the true count.
    pub(crate) fn read(br: &mut Reader) -> Result<Self> {
        let packed = br.read_u8()?;
        let length_low = br.read_u8()?;
        let count_low = br.read_u8()?;
        let (r#type, length_high) =
            if br.big_endian { (packed >> 5, packed & 0x1F) } else { (packed & 7, packed >> 3) };
        let length = usize::from(length_high) << 8 | usize::from(length_low);
        let count = length.saturating_sub(HEADER_SIZE) / PIECE_SIZE;
        if length != HEADER_SIZE + count * PIECE_SIZE || count & 0xFF != usize::from(count_low) {
            return Err(Error::invalid_data(format!(
                "Break block length 0x{length:X} does not match its piece count {count_low}."
            )));
        }
        Ok(Self { r#type, pieces: br.read_u64s(count)? })
    }

    pub(crate) fn write(&self, bw: &mut Writer) -> Result<()> {
        if self.pieces.len() > Self::MAX_PIECES {
            return Err(Error::invalid_operation(format!(
                "Break data can hold at most {} pieces, but has {}.",
                Self::MAX_PIECES,
                self.pieces.len()
            )));
        }
        if self.r#type > 7 {
            return Err(Error::invalid_operation(format!("Break data type {} does not fit in 3 bits.", self.r#type)));
        }
        let length = self.size();
        let length_high = (length >> 8) as u8;
        bw.write_u8(if bw.big_endian { self.r#type << 5 | length_high } else { self.r#type | length_high << 3 });
        bw.write_bytes(&[length as u8, self.pieces.len() as u8]);
        bw.write_u64s(&self.pieces);
        Ok(())
    }
}
