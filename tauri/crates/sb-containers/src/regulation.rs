//! The regulation: the binder with a game's params, encrypted in the games since Dark Souls II.

use crate::{
    crypto::{self, Iv},
    dcx, file, keys, Bnd4, DcxType, Game, ReadOptions,
};
use sb_io::{Error, Reader, Result, SoulsFile};

fn cbc_key(game: Game) -> Option<&'static [u8; 32]> {
    match game {
        Game::Ds3 => Some(&keys::DS3_REGULATION_KEY),
        Game::Er => Some(&keys::ER_REGULATION_KEY),
        Game::Ac6 => Some(&keys::AC6_REGULATION_KEY),
        Game::Nr => Some(&keys::NR_REGULATION_KEY),
        _ => None,
    }
}

/// Reads the regulation of DS2, DS3, ER, AC6 or NR, encrypted or not, and the compression to write it back with.
///
/// A regulation that is neither encrypted nor compressed (mods have those) gets the compression of the game's own,
/// except in DS2.
pub fn decrypt_regulation(data: &[u8], game: Game, options: &ReadOptions) -> Result<(Bnd4, DcxType)> {
    let own_compression = match game {
        Game::Ds2 | Game::Ds2s => DcxType::None,
        Game::Ds3 => DcxType::DcxDflt10000_44_9,
        Game::Er | Game::Nr => DcxType::DcxZstd,
        Game::Ac6 => DcxType::DcxDflt11000_44_9_15,
        _ => return Err(Error::unsupported(format!("The regulation of {game:?} isn't encrypted."))),
    };

    let (binder, compression) = dcx::unwrap_dcx(data, options)?;
    if Bnd4::is(&binder) {
        let mut br = Reader::new(false, &binder);
        br.ignore_asserts = options.ignore_asserts;
        let compression = if compression == DcxType::None { own_compression } else { compression };
        return Ok((file::with_dcx_fallback(options.dcx_fallback, || Bnd4::read_from(&mut br))?, compression));
    }

    let decrypted = if let Some(key) = cbc_key(game) {
        crypto::decrypt_byte_array(key, data)?
    } else {
        let too_short = || Error::invalid_data("The data is too short to be a Dark Souls II regulation.");
        let mut iv = [0; 16];
        iv[0] = 0x80;
        iv[1..12].copy_from_slice(data.get(..11).ok_or_else(too_short)?);
        iv[15] = 1;
        crypto::decrypt_aes_ctr(data.get(32..).ok_or_else(too_short)?, &keys::DS2_REGULATION_KEY, &iv)?
    };
    file::read_file_with(&decrypted, options)
}

/// Writes and encrypts the regulation of DS3, ER, AC6 or NR. The IV is random unless given.
pub fn encrypt_regulation(regulation: &Bnd4, compression: DcxType, game: Game, iv: Option<Iv>) -> Result<Vec<u8>> {
    let key = cbc_key(game)
        .ok_or_else(|| Error::unsupported(format!("The regulation of {game:?} can't be written encrypted.")))?;
    crypto::encrypt_byte_array(key, &file::write_file(regulation, compression)?, iv)
}
