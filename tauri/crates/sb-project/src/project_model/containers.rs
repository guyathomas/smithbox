//! What every editor needs to read and write the games' containers as the project and the user's settings say.

use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_settings::{ParamSaveCompressionType, Settings};

use crate::vfs::Text;

pub fn containers_game(game: ProjectType) -> Result<Game> {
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

pub fn read_options(game: Game, settings: &Settings) -> ReadOptions {
    let dcx_fallback = settings.program.System_Apply_DCX_Heuristic.then(|| DcxType::fallback_for(game)).flatten();
    ReadOptions { ignore_asserts: settings.program.System_Ignore_Read_Asserts, dcx_fallback }
}

/// The compression that the user wants for all saved files (`ParamSaveCompression`, which isn't only for params). `None` for that of each file.
/// Elden Ring and Sekiro can't read KRAK_MAX, and the setting may have been made for another game.
pub fn compression_override(game: ProjectType, settings: &Settings) -> Option<DcxType> {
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

/// The compression to write a file with that had `used` (`ProjectUtils.SaveCompression`). The user's choice isn't for files
/// that have none, unlike in C#: the games read those from where they don't look for one.
pub fn save_compression(game: ProjectType, settings: &Settings, used: DcxType) -> DcxType {
    compression_override(game, settings).filter(|_| used != DcxType::None).unwrap_or(used)
}

/// Compresses a file for a save. What the Oodle library wrote is read back first: a fault there would otherwise only show in
/// the game. `text` gives the message in the user's language.
pub fn compress_for_save(plain: Vec<u8>, compression: DcxType, text: &Text) -> Result<Vec<u8>> {
    if compression == DcxType::None {
        return Ok(plain);
    }
    let data = sb_containers::compress(&plain, compression)?;
    if is_kraken(compression) && sb_containers::decompress(&data)?.0 != plain {
        return Err(AppError::internal(text("PARAM_Save_Compression_Failed", &[])));
    }
    Ok(data)
}

pub fn is_kraken(compression: DcxType) -> bool {
    matches!(compression, DcxType::DcxKrak | DcxType::DcxKrakMax)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_compression_is_for_files_that_have_one() {
        let mut settings = Settings::default();
        let of = |settings: &Settings, game, used| save_compression(game, settings, used);
        assert_eq!(of(&settings, ProjectType::ER, DcxType::DcxDflt11000_44_9), DcxType::DcxDflt11000_44_9);
        settings.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_KRAK_MAX;
        assert_eq!(of(&settings, ProjectType::AC6, DcxType::DcxZstd), DcxType::DcxKrakMax);
        assert_eq!(of(&settings, ProjectType::AC6, DcxType::None), DcxType::None);
        assert_eq!(of(&settings, ProjectType::ER, DcxType::DcxZstd), DcxType::DcxZstd, "its game can't read it");
    }

    #[test]
    fn a_compressed_file_is_what_it_was() {
        let text = crate::vfs::english();
        let plain = b"smithbox".repeat(100);
        assert_eq!(compress_for_save(plain.clone(), DcxType::None, &text).unwrap(), plain);
        let data = compress_for_save(plain.clone(), DcxType::DcxZstd, &text).unwrap();
        assert_eq!(sb_containers::decompress(&data).unwrap(), (plain, DcxType::DcxZstd));
    }
}
