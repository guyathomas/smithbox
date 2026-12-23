use crate::{Reader, Result, Writer};

/// A game file format, without the compression around it (`sb_containers` handles DCX).
pub trait SoulsFile: Sized {
    /// Whether the data looks like this format. An error means it doesn't.
    fn matches(br: &mut Reader) -> Result<bool>;

    fn read_from(br: &mut Reader) -> Result<Self>;

    fn write_to(&self, bw: &mut Writer) -> Result<()>;

    /// Checks for problems that would make a broken file. Runs before every write.
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn is(data: &[u8]) -> bool {
        !data.is_empty() && Self::matches(&mut Reader::new(false, data)).unwrap_or(false)
    }

    /// Reads uncompressed data.
    fn from_bytes(data: &[u8]) -> Result<Self> {
        Self::from_bytes_with(data, false)
    }

    /// Reads uncompressed data, accepting unexpected values if the "Ignore asserts" setting is on.
    fn from_bytes_with(data: &[u8], ignore_asserts: bool) -> Result<Self> {
        let mut br = Reader::new(false, data);
        br.ignore_asserts = ignore_asserts;
        Self::read_from(&mut br)
    }

    /// Writes uncompressed data.
    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut bw = Writer::new(false);
        self.write_to(&mut bw)?;
        bw.finish()
    }
}
