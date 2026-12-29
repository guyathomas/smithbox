//! Which files have the params of each game, and what is particular to them.

use sb_containers::{Bnd3, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{ProjectType, Result};
use sb_params::Param;
use sb_project::vfs::VfsPath;
use sha2::{Digest, Sha256};

/// What a regulation export inherits from the game. Include all members in order, including
/// unreadable params and files the editor doesn't open. The outer encoding can change on a re-save.
pub(crate) fn regulation_revision(binder: &Bnd4) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update([
        binder.format.bits(),
        binder.unk04.into(),
        binder.unk05.into(),
        binder.big_endian.into(),
        binder.bit_big_endian.into(),
        binder.unicode.into(),
        binder.extended,
    ]);
    hash.update(binder.version.len().to_le_bytes());
    hash.update(binder.version.as_bytes());
    for file in &binder.files {
        hash.update(file.id.to_le_bytes());
        hash.update([file.flags.bits(), file.compression_type as u8, file.name.is_some().into()]);
        if let Some(name) = &file.name {
            hash.update(name.len().to_le_bytes());
            hash.update(name.as_bytes());
        }
        hash.update(file.bytes.len().to_le_bytes());
        hash.update(&file.bytes);
    }
    hash.finalize().into()
}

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
pub(super) const DB_NETWORK: &str = "param/gameparam/gameparam_nt.parambnd.dcx";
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
            vec![main(&[DB_NETWORK], Kind::Bnd4), system(), graphics(true)]
        }
        ProjectType::DB => vec![main(&[GAME], Kind::Bnd4), system(), graphics(true)],
        ProjectType::DS2 | ProjectType::DS2S | ProjectType::DS3 | ProjectType::Undefined => Vec::new(),
    }
}

/// Whether params can have a type that isn't theirs or none, so that `Param Type Info.json` has it.
pub(super) fn has_tentative_types(game: ProjectType) -> bool {
    matches!(game, ProjectType::AC6 | ProjectType::SDT | ProjectType::DS3)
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
        parse_version(self.version_text())
    }

    pub fn version_text(&self) -> &str {
        match self {
            Self::Bnd3(binder) => &binder.version,
            Self::Bnd4(binder) => &binder.version,
        }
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

    /// Which of them a param is, by its name.
    pub fn of_name(name: &str) -> Option<Self> {
        let prefix = name.split_once('_')?.0;
        Self::ALL.into_iter().find(|param| param.prefix().eq_ignore_ascii_case(prefix))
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
