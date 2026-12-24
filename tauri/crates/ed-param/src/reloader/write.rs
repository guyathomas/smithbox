//! Writes params into the running game (`ParamReloader.cs`). Only rows that the game has already get new values.

use std::collections::HashMap;

use sb_contract::{AppError, ProjectType, Result};
use sb_params::{param_util, DefType, Param};
use sb_process::game_link::{offset, Game};

use super::offsets::{map_name, Base, ReloaderOffsets};
use crate::bank::ParamDoc;

/// The header of a param has 2 bytes for it, whatever is read.
const MOST_ROWS: i32 = u16::MAX as i32;

/// What came of it.
#[derive(Debug, Default)]
pub struct Written {
    /// The params that the game has, and the fields in them that had another value there.
    pub params: usize,
    pub fields: usize,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The offsets have no slot for this param.
    Unknown(String),
    /// The pattern isn't in this version of the game.
    NoRepository(String),
    /// What is in the slot is no param.
    NoParam(String),
    /// The game has a row that the project doesn't have, so what follows wasn't written.
    ExtraRow { param: String, id: i32, index: usize },
    /// The param is for another map than the loaded one.
    OtherMap { param: String, loaded: u32 },
    /// The same for several params.
    OtherMaps { count: usize, loaded: u32 },
}

/// The params of a game, where the numbers in memory have its size.
struct Memory<'a> {
    game: &'a Game,
    is_32_bit: bool,
}

impl Memory<'_> {
    fn pointer(&self, address: u64) -> Result<u64> {
        let pointer = match self.is_32_bit {
            true => u32::from_le_bytes(self.game.read_array(address)?).into(),
            false => self.game.read_pointer(address)?,
        };
        if pointer == 0 {
            return Err(AppError::refused("The game hasn't loaded this yet"));
        }
        Ok(pointer)
    }

    fn follow(&self, start: u64, path: &[i32]) -> Result<u64> {
        path.iter().try_fold(start, |address, step| self.pointer(offset(address, *step)))
    }
}

/// Every param that was asked for, or that the offsets have when all were.
pub fn write_params(
    game: &Game,
    project: ProjectType,
    offsets: &ReloaderOffsets,
    docs: &[ParamDoc],
    // Told how many are done. Its error ends it
    progress: impl Fn(usize) -> Result<()>,
) -> Result<Written> {
    let memory = Memory { game, is_32_bit: project == ProjectType::DS1 };
    let image = offsets.bases.iter().any(|base| base.repository.pattern.is_some()).then(|| game.image());
    let repositories: Vec<_> = offsets
        .bases
        .iter()
        .map(|base| match &image {
            // A pattern that isn't there says that the distance isn't right either
            Some(image) if base.repository.pattern.is_some() => base.repository.found(game, image),
            _ => base.repository.fixed(game),
        })
        .collect();
    drop(image);

    let mut written = Written::default();
    let mut others = Vec::new();
    for (done, doc) in docs.iter().enumerate() {
        progress(done)?;
        let mut is_known = false;
        for (base, repository) in offsets.bases.iter().zip(&repositories) {
            let Some((slot, map)) = base.slot(&doc.name) else { continue };
            is_known = true;
            let Some(mut repository) = *repository else {
                written.problems.push(Problem::NoRepository(doc.name.clone()));
                continue;
            };
            // It has a repository of its own, whose pointer is a bit behind that of the others
            if doc.name == "ThrowParam" {
                match project {
                    ProjectType::DS1 => repository = offset(repository, 0x10),
                    ProjectType::DS1R => repository = offset(repository, 0x1E0),
                    _ => {}
                }
            }
            let Ok(owner) = memory.pointer(repository).and_then(|start| memory.follow(start, &base.outer_path)) else {
                written.problems.push(Problem::NoParam(doc.name.clone()));
                continue;
            };
            if let Some((map, at)) = map.zip(base.map_id) {
                let loaded = game.read_i32(offset(owner, at)).map(i32::cast_unsigned).unwrap_or_default();
                if loaded != map {
                    others.push((doc.name.clone(), loaded));
                    continue;
                }
            }
            let address = memory.pointer(offset(owner, slot)).and_then(|start| memory.follow(start, &base.inner_path));
            // When it can't be read or written, the slot isn't what it should be, or the game has ended
            let done = address.and_then(|address| write_param(game, project, base, doc, address));
            match done.ok().flatten() {
                Some((fields, extra)) => {
                    written.params += 1;
                    written.fields += fields;
                    written.problems.extend(extra);
                }
                None => written.problems.push(Problem::NoParam(doc.name.clone())),
            }
        }
        if !is_known {
            written.problems.push(Problem::Unknown(doc.name.clone()));
        }
    }
    let count = others.len();
    written.problems.extend(others.pop().map(|(param, loaded)| match docs.len() {
        1 => Problem::OtherMap { param, loaded },
        _ => Problem::OtherMaps { count, loaded },
    }));
    Ok(written)
}

/// The number of fields that were changed. None when this is no param with rows.
fn write_param(
    game: &Game,
    project: ProjectType,
    base: &Base,
    doc: &ParamDoc,
    address: u64,
) -> Result<Option<(usize, Option<Problem>)>> {
    let param = doc.param();
    let count = match project {
        ProjectType::DS1 | ProjectType::DS1R | ProjectType::DS2S => {
            game.read_array(offset(address, base.count)).map(|count| i16::from_le_bytes(count).into())
        }
        _ => game.read_i32(offset(address, base.count)),
    };
    let Some(count) = count.ok().filter(|count| (1..=MOST_ROWS).contains(count)) else { return Ok(None) };
    let (Ok(size), Ok(pointer)) = (usize::try_from(base.row_size), usize::try_from(base.row_pointer)) else {
        return Ok(None);
    };
    if size < pointer + 4 {
        return Ok(None);
    }
    let Ok(headers) = game.read(offset(address, base.rows), count as usize * size) else { return Ok(None) };

    // The second row with an ID is the second one with it in the project, and so on
    let mut rows: HashMap<i32, Vec<usize>> = HashMap::new();
    for (index, row) in param.rows().iter().enumerate().rev() {
        rows.entry(row.id).or_default().push(index);
    }
    let fields = written_fields(param);
    let Some(end) = fields.iter().map(|(start, size)| start + size).max() else { return Ok(Some((0, None))) };
    let mut changed = 0;
    let mut there = vec![0; end];
    for (index, header) in headers.chunks_exact(size).enumerate() {
        let number = |at: usize| i32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let (id, data) = (number(0), number(pointer));
        if id < 0 || data < 0 {
            continue;
        }
        let Some(row) = rows.get_mut(&id).and_then(Vec::pop) else {
            return Ok(Some((changed, Some(Problem::ExtraRow { param: doc.name.clone(), id, index }))));
        };
        let new = param.row_data(row)?;
        let data = offset(address, data);
        game.read_into(data, &mut there)?;
        // One at a time, since the game may be using the others
        for (start, size) in &fields {
            let field = *start..start + size;
            if new[field.clone()] != there[field.clone()] {
                game.write(data + *start as u64, &new[field])?;
                changed += 1;
            }
        }
    }
    Ok(Some((changed, None)))
}

/// Where the values that are written are in a row, with their sizes. Fields of bits share one. Texts and lists of bytes stay
/// as the game has them.
fn written_fields(param: &Param) -> Vec<(usize, usize)> {
    let is_written = |column: &&sb_params::Column| {
        let is_text = matches!(column.display_type(), DefType::Dummy8 | DefType::FixStr | DefType::FixStrW);
        column.is_bit_field() || !is_text
    };
    let place = |column: &sb_params::Column| {
        (column.byte_offset() as usize, param_util::value_size(column.display_type()) as usize)
    };
    let mut fields: Vec<_> = param.columns().iter().filter(is_written).map(place).collect();
    fields.dedup();
    fields
}

impl Problem {
    /// The key of its text, and what goes into that.
    pub fn text(&self) -> (&'static str, Vec<String>) {
        match self {
            Self::Unknown(param) => ("PARAM_Tools_Reloader_Missing_Param_Offset", vec![param.clone()]),
            Self::NoRepository(param) => ("PARAM_Tools_Reloader_Missing_AOB", vec![param.clone()]),
            Self::NoParam(param) => ("PARAM_Tools_Reloader_Invalid_Offset", vec![param.clone()]),
            Self::ExtraRow { param, id, index } => {
                ("PARAM_Tools_Reloader_Missing_In_Editor", vec![param.clone(), id.to_string(), index.to_string()])
            }
            Self::OtherMap { param, loaded } => {
                ("PARAM_Tools_Reloader_Map_Not_Loaded", vec![param.clone(), map_name(*loaded)])
            }
            Self::OtherMaps { count, loaded } => {
                ("PARAM_Tools_Reloader_Map_Params_Skipped", vec![count.to_string(), map_name(*loaded)])
            }
        }
    }
}
