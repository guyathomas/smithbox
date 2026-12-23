//! Which files have the params of each game, and what is particular to them.

use sb_containers::{Bnd3, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_params::Param;
use sb_project::vfs::VfsPath;
use sb_settings::{ParamSaveCompressionType, Settings};

/// A file with params that was read.
#[derive(Debug, Clone)]
pub(super) struct ParamFile {
    pub path: VfsPath,
    pub kind: Kind,
    pub role: Role,
    /// When it isn't `path`. It becomes the one to start from once it exists.
    pub write_to: Option<VfsPath>,
    /// For a file that every project of the game needs and that wasn't found: the text that a save warns with.
    pub missing: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Bnd3,
    Bnd4,
    /// An encrypted BND4.
    Regulation,
    /// A single param.
    Loose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Has the version of the game.
    Game,
    System,
    Graphics,
    Event,
    Draw,
    /// Dark Souls III: the file that has the params in the loose mode.
    LooseGame,
    /// Dark Souls II
    Loose,
    /// Sekiro
    FarModel,
}

impl Role {
    /// The localization keys of the messages when it can't be read, and when it isn't there for a save.
    pub fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::Game | Self::LooseGame => {
                ("PARAM_Data_Failed_to_Load_GameParam", "PARAM_Data_Failed_to_Locate_Param_Path")
            }
            Self::System => ("PARAM_Data_Failed_to_Load_SystemParam", "PARAM_Data_Failed_to_Locate_System_Param_Path"),
            Self::Graphics => {
                ("PARAM_Data_Failed_to_Load_GraphicsParam", "PARAM_Data_Failed_to_Locate_Graphics_Param_Path")
            }
            Self::Event => ("PARAM_Data_Failed_to_Load_EventParam", "PARAM_Data_Failed_to_Locate_Event_Param_Path"),
            Self::Draw => ("PARAM_Data_Failed_to_Load_DrawParam", "PARAM_Data_Failed_to_Locate_Param_Path"),
            Self::Loose => ("PARAM_Data_Failed_Read_Param", "PARAM_Data_Failed_to_Locate_Param_Path"),
            Self::FarModel => ("PARAM_Data_Failed_to_Load_FarModelParam", "PARAM_Data_Failed_to_Locate_Param_Path"),
        }
    }
}

pub(super) const DES_GAME: [&str; 4] = [
    "param/gameparam/gameparamna.parambnd.dcx",
    "param/gameparam/gameparamna.parambnd",
    "param/gameparam/gameparam.parambnd.dcx",
    "param/gameparam/gameparam.parambnd",
];
pub(super) const DS2_REGULATION: &str = "enc_regulation.bnd.dcx";
pub(super) const DS3_REGULATION: &str = "Data0.bdt";
pub(super) const DS3_LOOSE: &str = "param/gameparam/gameparam_dlc2.parambnd.dcx";

const GAME: &str = "param/gameparam/gameparam.parambnd.dcx";
const SYSTEM: &str = "param/systemparam/systemparam.parambnd.dcx";
const GRAPHICS: &str = "param/graphicsconfig/graphicsconfig.parambnd.dcx";
const EVENT: &str = "param/eventparam/eventparam.parambnd.dcx";

/// A file to look for.
pub(super) struct Wanted {
    /// The first one that is there counts.
    pub paths: &'static [&'static str],
    pub kind: Kind,
    pub role: Role,
    pub is_required: bool,
    pub write_to: Option<&'static str>,
}

/// The files with fixed names, but for those of Dark Souls II and III, whose loading depends on settings.
pub(super) fn wanted(game: ProjectType) -> Vec<Wanted> {
    let file = |paths, kind, role, is_required| Wanted { paths, kind, role, is_required, write_to: None };
    let main = |paths, kind| file(paths, kind, Role::Game, true);
    let system = || file(&[SYSTEM], Kind::Bnd4, Role::System, true);
    let graphics = |is_required| file(&[GRAPHICS], Kind::Bnd4, Role::Graphics, is_required);
    let event = |is_required| file(&[EVENT], Kind::Bnd4, Role::Event, is_required);
    match game {
        ProjectType::DES => vec![main(&DES_GAME, Kind::Bnd3)],
        ProjectType::DS1 => vec![Wanted {
            write_to: Some("param/GameParam/GameParam.parambnd"),
            ..main(&["param/GameParam/GameParam.parambnd", "param/GameParam/GameParam.parambnd.dcx"], Kind::Bnd3)
        }],
        ProjectType::DS1R => vec![main(&["param/GameParam/GameParam.parambnd.dcx"], Kind::Bnd3)],
        ProjectType::BB => vec![main(&[GAME], Kind::Bnd4)],
        ProjectType::SDT => vec![main(&[GAME], Kind::Bnd4), graphics(false)],
        ProjectType::ER => vec![main(&["regulation.bin"], Kind::Regulation), system()],
        ProjectType::AC6 => vec![main(&["regulation.bin"], Kind::Regulation), system(), graphics(true), event(true)],
        ProjectType::NR => vec![main(&["regulation.bin"], Kind::Regulation), system(), event(false)],
        // The key of their regulation.bin isn't known
        ProjectType::DB_NT => {
            vec![main(&["param/gameparam/gameparam_nt.parambnd.dcx"], Kind::Bnd4), system(), graphics(true)]
        }
        ProjectType::DB => vec![main(&[GAME], Kind::Bnd4), system(), graphics(true)],
        ProjectType::DS2 | ProjectType::DS2S | ProjectType::DS3 | ProjectType::Undefined => Vec::new(),
    }
}

/// Whether params can have a type that isn't theirs or none, so that `Param Type Info.json` has it.
pub(super) fn has_tentative_types(game: ProjectType) -> bool {
    matches!(game, ProjectType::AC6 | ProjectType::SDT | ProjectType::DS3)
}

pub(super) fn containers_game(game: ProjectType) -> Result<Game> {
    Ok(match game {
        ProjectType::DES => Game::Des,
        ProjectType::DS1 => Game::Ds1,
        ProjectType::DS1R => Game::Ds1r,
        ProjectType::DS2 => Game::Ds2,
        ProjectType::DS2S => Game::Ds2s,
        ProjectType::DS3 => Game::Ds3,
        ProjectType::BB => Game::Bb,
        ProjectType::SDT => Game::Sdt,
        ProjectType::ER => Game::Er,
        ProjectType::AC6 => Game::Ac6,
        ProjectType::NR => Game::Nr,
        ProjectType::DB_NT => Game::DbNt,
        ProjectType::DB => Game::Db,
        ProjectType::Undefined => return Err(AppError::unsupported("The project has no game")),
    })
}

pub(super) fn read_options(game: Game, settings: &Settings) -> ReadOptions {
    let dcx_fallback = settings.program.System_Apply_DCX_Heuristic.then(|| DcxType::fallback_for(game)).flatten();
    ReadOptions { ignore_asserts: settings.program.System_Ignore_Read_Asserts, dcx_fallback }
}

/// The compression that the user wants for all saved params (`ParamSaveCompression`). `None` for that of each file.
/// Elden Ring and Sekiro can't read KRAK_MAX, and the setting may have been made for another game.
pub(super) fn compression_override(game: ProjectType, settings: &Settings) -> Option<DcxType> {
    use ParamSaveCompressionType as Setting;
    let setting = settings.param_editor.ParamEditor_CompressionOverride;
    Some(match setting {
        Setting::Default => return None,
        Setting::None => DcxType::None,
        Setting::Zlib => DcxType::Zlib,
        Setting::DCP_EDGE => DcxType::DcpEdge,
        Setting::DCP_DFLT => DcxType::DcpDflt,
        Setting::DCX_ZSTD => DcxType::DcxZstd,
        Setting::DCX_EDGE => DcxType::DcxEdge,
        Setting::DCX_DFLT_10000_24_9 => DcxType::DcxDflt10000_24_9,
        Setting::DCX_DFLT_10000_44_9 => DcxType::DcxDflt10000_44_9,
        Setting::DCX_DFLT_11000_44_8 => DcxType::DcxDflt11000_44_8,
        Setting::DCX_DFLT_11000_44_9 => DcxType::DcxDflt11000_44_9,
        Setting::DCX_DFLT_11000_44_9_15 => DcxType::DcxDflt11000_44_9_15,
        Setting::DCX_KRAK => DcxType::DcxKrak,
        Setting::DCX_KRAK_MAX if matches!(game, ProjectType::ER | ProjectType::SDT) => return None,
        Setting::DCX_KRAK_MAX => DcxType::DcxKrakMax,
        // One of a newer program
        _ => return None,
    })
}

/// Rows that a patch of Elden Ring made longer, in params of mods that were only half brought to that version. The new
/// bytes are zero. To be called before the paramdef is applied; `version` is that of the regulation.
pub fn expand_rows(game: ProjectType, version: u64, param: &mut Param) -> Result<bool> {
    let (since, old, new) = match param.param_type.as_deref() {
        Some("CHR_MODEL_PARAM_ST") => (10_601_000, 12, 16),
        Some("GAME_SYSTEM_COMMON_PARAM_ST") => (11_101_000, 880, 1024),
        Some("POSTURE_CONTROL_PARAM_WEP_RIGHT_ST") => (11_101_000, 112, 144),
        Some("SIGN_PUDDLE_PARAM_ST") => (11_101_000, 32, 48),
        _ => return Ok(false),
    };
    Ok(game == ProjectType::ER && version >= since && param.expand_row_size(old, new)?)
}

/// `ulong.TryParse`, 0 when it isn't a number.
pub(super) fn parse_version(text: &str) -> u64 {
    let text = text.trim_end_matches('\0').trim();
    text.strip_prefix('+').unwrap_or(text).parse().unwrap_or(0)
}

/// `Path.GetFileNameWithoutExtension` for a name in a binder: `EquipParamWeapon`.
pub(super) fn stem(name: &str) -> &str {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub(super) fn has_extension(name: &str, extension: &str) -> bool {
    let start = name.len().checked_sub(extension.len());
    start.and_then(|start| name.get(start..)).is_some_and(|end| end.eq_ignore_ascii_case(extension))
}

/// A binder of either kind.
pub(super) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl AnyBinder {
    pub fn read(data: &[u8], kind: Kind, game: Game, options: &ReadOptions) -> Result<(Self, DcxType)> {
        Ok(match kind {
            Kind::Bnd3 => {
                let (binder, compression) = sb_containers::read_file_with::<Bnd3>(data, options)?;
                (Self::Bnd3(binder), compression)
            }
            Kind::Regulation => {
                let (binder, compression) = sb_containers::decrypt_regulation(data, game, options)?;
                (Self::Bnd4(binder), compression)
            }
            Kind::Bnd4 | Kind::Loose => {
                let (binder, compression) = sb_containers::read_file_with::<Bnd4>(data, options)?;
                (Self::Bnd4(binder), compression)
            }
        })
    }

    /// That of Dark Souls II is written as it is: its games read it without the encryption.
    pub fn write(&self, kind: Kind, game: Game, compression: DcxType) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => sb_containers::write_file(binder, compression)?,
            Self::Bnd4(binder) if kind == Kind::Regulation && !matches!(game, Game::Ds2 | Game::Ds2s) => {
                // C# writes no IV either
                sb_containers::encrypt_regulation(binder, compression, game, Some([0; 16]))?
            }
            Self::Bnd4(binder) => sb_containers::write_file(binder, compression)?,
        })
    }

    pub fn version(&self) -> u64 {
        parse_version(match self {
            Self::Bnd3(binder) => &binder.version,
            Self::Bnd4(binder) => &binder.version,
        })
    }

    pub fn files(&self) -> &[sb_containers::BinderFile] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<sb_containers::BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }
}

/// Dark Souls II: the params of a map with what is placed in it, one file for each map (`ParamLocator.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapParam {
    Generator,
    GeneratorLocation,
    GeneratorRegist,
    Event,
    EventLocation,
    ObjectInstance,
}

impl MapParam {
    pub const ALL: [Self; 6] = [
        Self::Generator,
        Self::GeneratorLocation,
        Self::GeneratorRegist,
        Self::Event,
        Self::EventLocation,
        Self::ObjectInstance,
    ];

    fn prefix(self) -> &'static str {
        match self {
            Self::Generator => "generatorparam",
            Self::GeneratorLocation => "generatorlocation",
            Self::GeneratorRegist => "generatorregistparam",
            Self::Event => "eventparam",
            Self::EventLocation => "eventlocation",
            Self::ObjectInstance => "mapobjectinstanceparam",
        }
    }

    /// `generatorparam_m10_02_00_00`
    pub fn name(self, map: &str) -> String {
        format!("{}_{map}", self.prefix())
    }

    /// `/Param/generatorparam_m10_02_00_00.param`
    pub fn path(self, map: &str) -> Result<VfsPath> {
        VfsPath::new(&format!("Param/{}.param", self.name(map)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_versions() {
        assert_eq!(stem(r"N:\GR\data\Param\param\GameParam\EquipParamWeapon.param"), "EquipParamWeapon");
        assert_eq!(["a/b.c.param", "none", ".param", ""].map(stem), ["b.c", "none", "", ""]);
        assert!(
            has_extension("a.PARAM", ".param") && !has_extension("param", ".param") && !has_extension("éa", ".param")
        );
        let versions = ["11601000", " +7 ", "11601000\0", "07D7R6", "", "-1", "99999999999999999999"];
        assert_eq!(versions.map(parse_version), [11_601_000, 7, 11_601_000, 0, 0, 0, 0]);
        assert_eq!(
            MapParam::ObjectInstance.path("m10_02_00_00").unwrap().as_str(),
            "/Param/mapobjectinstanceparam_m10_02_00_00.param"
        );
    }
}
