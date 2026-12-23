use crate::formats::{
    binder4, dcx, emevd, esd, ffx, flver, fmg, fxr, gparam, light, matbin, msb, mtd, param, tae, tpf,
};
use crate::{GameFile, GameReadReport, ReadError};

/// Reads one format the way the game's executable does. Has no state.
pub(crate) trait GameFileReader: Sync {
    /// Its class in the C# program, whose readers run in the order of these names.
    fn name(&self) -> &'static str;

    /// Whether this reader is for the file, by its content first and then its name.
    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError>;

    /// Reads the whole file and adds an issue for each rule it breaks.
    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError>;
}

/// All readers, by [`GameFileReader::name`].
pub(crate) static READERS: &[&dyn GameFileReader] = &[
    &binder4::Bhf4GameReader,
    &binder4::Bnd4GameReader,
    &dcx::DcxGameReader,
    &emevd::EmevdGameReader,
    &esd::EsdGameReader,
    &ffx::FfxGameReader,
    &fxr::FfxbndGameReader,
    &flver::FlverGameReader,
    &fmg::FmgGameReader,
    &fxr::FxrGameReader,
    &gparam::GparamGameReader,
    &light::LightGameReader,
    &matbin::MatbinGameReader,
    &msb::MsbGameReader,
    &mtd::MtdGameReader,
    &param::ParamGameReader,
    &tae::TaeGameReader,
    &tpf::TpfGameReader,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_are_in_order() {
        assert!(READERS.iter().map(|reader| reader.name()).is_sorted());
    }
}
