//! Reading and writing containers as the project and the user's settings say.

use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_project::vfs::Text;
use sb_settings::Settings;

fn containers_game(game: ProjectType) -> Option<Game> {
    Some(match game {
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
        ProjectType::Undefined => return None,
    })
}

pub(super) fn read_options(game: ProjectType, settings: &Settings) -> ReadOptions {
    let fallback = settings.program.System_Apply_DCX_Heuristic.then(|| containers_game(game)).flatten();
    ReadOptions {
        ignore_asserts: settings.program.System_Ignore_Read_Asserts,
        dcx_fallback: fallback.and_then(DcxType::fallback_for),
    }
}

/// Compresses a binder as it was. What the Oodle library wrote is read back first, because a fault there would otherwise
/// only show in the game.
pub(super) fn compress(plain: Vec<u8>, compression: DcxType, text: &Text) -> Result<Vec<u8>> {
    if compression == DcxType::None {
        return Ok(plain);
    }
    let data = sb_containers::compress(&plain, compression)?;
    let is_kraken = matches!(compression, DcxType::DcxKrak | DcxType::DcxKrakMax);
    if is_kraken && sb_containers::decompress(&data)?.0 != plain {
        return Err(AppError::internal(text("PARAM_Save_Compression_Failed", &[])));
    }
    Ok(data)
}
