use sb_containers::{dcx, DcxType, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_io::SoulsFile;
use sb_msb::{ac6, bb, db_nt, des, ds1, ds2, ds3, er, nr, sdt};
use sb_msb::{Entry, MissingReference, Msb, MsbEntry, MsbParam, Param};

/// The map of any game (`IMsb`). [`Msb`] has what works for all of them.
#[derive(Debug, Clone, PartialEq)]
#[allow(non_camel_case_types)]
pub enum MapFile {
    DES(des::MapFile),
    /// Both versions of the first Dark Souls.
    DS1(ds1::MapFile),
    /// Both versions of Dark Souls II.
    DS2(ds2::MapFile),
    BB(bb::MapFile),
    DS3(ds3::MapFile),
    SDT(sdt::MapFile),
    ER(er::MapFile),
    NR(nr::MapFile),
    AC6(ac6::MapFile),
    DB_NT(db_nt::MapFile),
}

/// Does the same with the map of any game.
macro_rules! with_map {
    ($file:expr, $msb:ident => $result:expr) => {
        match $file {
            MapFile::DES($msb) => $result,
            MapFile::DS1($msb) => $result,
            MapFile::DS2($msb) => $result,
            MapFile::BB($msb) => $result,
            MapFile::DS3($msb) => $result,
            MapFile::SDT($msb) => $result,
            MapFile::ER($msb) => $result,
            MapFile::NR($msb) => $result,
            MapFile::AC6($msb) => $result,
            MapFile::DB_NT($msb) => $result,
        }
    };
}
pub(super) use with_map;

/// A map without the entries that the editor writes itself. All other fields are named, so that a new one can't be
/// forgotten.
macro_rules! without_entries {
    ($game:ident, $msb:expr $(, poses: $poses:ident)? $(, keep: $($kept:ident),+)?) => {
        $game::MapFile {
            models: emptied(&$msb.models),
            events: emptied(&$msb.events),
            regions: emptied(&$msb.regions),
            parts: emptied(&$msb.parts),
            $($poses: emptied(&$msb.$poses),)?
            $($($kept: $msb.$kept.clone(),)+)?
        }
    };
}

impl MapFile {
    /// Whether the maps of a game can be read. Those of The Duskbloods can't yet, only those of its network test.
    pub fn is_supported(game: ProjectType) -> bool {
        !matches!(game, ProjectType::DB | ProjectType::Undefined)
    }

    /// An empty map.
    pub fn new(game: ProjectType) -> Result<Self> {
        Ok(match game {
            ProjectType::DES => Self::DES(Default::default()),
            ProjectType::DS1 | ProjectType::DS1R => Self::DS1(Default::default()),
            ProjectType::DS2 | ProjectType::DS2S => Self::DS2(Default::default()),
            ProjectType::BB => Self::BB(Default::default()),
            ProjectType::DS3 => Self::DS3(Default::default()),
            ProjectType::SDT => Self::SDT(Default::default()),
            ProjectType::ER => Self::ER(Default::default()),
            ProjectType::NR => Self::NR(Default::default()),
            ProjectType::AC6 => Self::AC6(Default::default()),
            ProjectType::DB_NT => Self::DB_NT(Default::default()),
            ProjectType::DB | ProjectType::Undefined => {
                return Err(AppError::unsupported(format!("Maps of {game:?} can't be read")));
            }
        })
    }

    /// The map to put the edited models, parts, regions and events into (`CreateForWrite`). What the editor doesn't
    /// manage is carried over from the file as it was.
    ///
    /// The part poses of Dark Souls II and III are objects of the map in the editor, so they aren't in it either.
    pub fn for_saving(original: &Self) -> Self {
        // The C# forgets the format of a Dark Souls II map, the byte order of a Dark Souls map, the versions of params
        // but for AC6, and the names of bones that no pose uses. The game may not read the map then
        match original {
            Self::DES(msb) => Self::DES(without_entries!(des, msb, keep: trees)),
            Self::DS1(msb) => Self::DS1(without_entries!(ds1, msb, keep: big_endian)),
            Self::DS2(msb) => {
                Self::DS2(without_entries!(ds2, msb, poses: part_poses, keep: format, routes, layers, bone_names))
            }
            Self::BB(msb) => Self::BB(without_entries!(bb, msb)),
            Self::DS3(msb) => {
                Self::DS3(without_entries!(ds3, msb, poses: parts_poses, keep: routes, layers, bone_names))
            }
            Self::SDT(msb) => Self::SDT(without_entries!(sdt, msb, keep: routes, layers, parts_poses, bone_names)),
            Self::ER(msb) => Self::ER(without_entries!(er, msb, keep: routes, layers)),
            Self::NR(msb) => Self::NR(without_entries!(nr, msb, keep: routes, layers)),
            Self::AC6(msb) => Self::AC6(without_entries!(ac6, msb, keep: routes, layers)),
            Self::DB_NT(msb) => Self::DB_NT(without_entries!(db_nt, msb, keep: routes, layers)),
        }
    }

    /// Reads a map file, compressed or not.
    pub fn read(game: ProjectType, data: &[u8], options: &ReadOptions) -> Result<Self> {
        // This comes first, so that a game without support is what the error says, and not its compression
        let mut map = Self::new(game)?;
        let (data, _) = dcx::unwrap_dcx(data, options)?;
        with_map!(&mut map, msb => *msb = SoulsFile::from_bytes_with(&data, options.ignore_asserts)?);
        Ok(map)
    }

    /// The file without compression.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(with_map!(self, msb => msb.to_bytes())?)
    }

    /// The compression that the game's map files have.
    pub fn compression(&self) -> DcxType {
        match self {
            Self::DES(_) | Self::DS1(_) | Self::DS2(_) => DcxType::None,
            Self::BB(_) | Self::DS3(_) | Self::SDT(_) | Self::ER(_) => DcxType::DcxDflt10000_44_9,
            Self::NR(_) | Self::DB_NT(_) => DcxType::DcxDflt11000_44_9_15,
            Self::AC6(_) => DcxType::DcxKrakMax,
        }
    }

    /// The file as the game reads it.
    pub fn to_compressed_bytes(&self) -> Result<Vec<u8>> {
        let data = self.to_bytes()?;
        match self.compression() {
            DcxType::None => Ok(data),
            compression => Ok(dcx::compress(&data, compression)?),
        }
    }

    pub fn models(&self) -> &dyn MsbParam {
        with_map!(self, msb => &msb.models)
    }

    pub fn models_mut(&mut self) -> &mut dyn MsbParam {
        with_map!(self, msb => &mut msb.models)
    }

    pub fn events(&self) -> &dyn MsbParam {
        with_map!(self, msb => &msb.events)
    }

    pub fn events_mut(&mut self) -> &mut dyn MsbParam {
        with_map!(self, msb => &mut msb.events)
    }

    pub fn regions(&self) -> &dyn MsbParam {
        with_map!(self, msb => &msb.regions)
    }

    pub fn regions_mut(&mut self) -> &mut dyn MsbParam {
        with_map!(self, msb => &mut msb.regions)
    }

    pub fn parts(&self) -> &dyn MsbParam {
        with_map!(self, msb => &msb.parts)
    }

    pub fn parts_mut(&mut self) -> &mut dyn MsbParam {
        with_map!(self, msb => &mut msb.parts)
    }

    /// The list with a C# name, such as `Routes`. `None` for a game without it.
    pub fn param(&self, name: &str) -> Option<&dyn MsbParam> {
        with_map!(self, msb => msb.param(name))
    }
}

impl Msb for MapFile {
    fn params(&self) -> Vec<(&'static str, &dyn MsbParam)> {
        with_map!(self, msb => msb.params())
    }

    fn params_mut(&mut self) -> Vec<(&'static str, &mut dyn MsbParam)> {
        with_map!(self, msb => msb.params_mut())
    }

    fn missing_references(&self) -> sb_io::Result<Vec<MissingReference>> {
        with_map!(self, msb => msb.missing_references())
    }
}

fn emptied<E: Entry>(param: &Param<E>) -> Param<E> {
    Param { version: param.version, entries: Vec::new() }
}

/// The entries of a param in their order.
pub fn entries(param: &dyn MsbParam) -> impl Iterator<Item = &dyn MsbEntry> {
    (0..param.len()).filter_map(|index| param.entry(index))
}
