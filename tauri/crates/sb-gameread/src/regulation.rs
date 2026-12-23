use std::borrow::Cow;

use sb_containers::{crypto, keys, Game};

use crate::ReadError;

/// Opens the encrypted file a game keeps its params in, so that what is inside can be checked. Gives the binder in it,
/// compressed or not, and the data as it is if this is no regulation or isn't encrypted.
pub(crate) fn open<'a>(game: Game, name: &str, data: &'a [u8]) -> Result<Cow<'a, [u8]>, ReadError> {
    let (file, key) = match game {
        Game::Er => ("regulation.bin", &keys::ER_REGULATION_KEY[..]),
        Game::Nr => ("regulation.bin", &keys::NR_REGULATION_KEY[..]),
        Game::Ac6 => ("regulation.bin", &keys::AC6_REGULATION_KEY[..]),
        Game::Ds3 => ("Data0.bdt", &keys::DS3_REGULATION_KEY[..]),
        Game::Ds2 | Game::Ds2s => ("enc_regulation.bnd.dcx", &keys::DS2_REGULATION_KEY[..]),
        _ => return Ok(data.into()),
    };
    let is_open = data.starts_with(b"BND4") || data.starts_with(b"DCX\0");
    if !name.eq_ignore_ascii_case(file) || data.len() <= 32 || is_open {
        return Ok(data.into());
    }
    if !matches!(game, Game::Ds2 | Game::Ds2s) {
        return Ok(crypto::decrypt_byte_array(key, data)?.into());
    }
    let mut iv = [0; 16];
    iv[0] = 0x80;
    iv[1..12].copy_from_slice(&data[..11]);
    iv[15] = 1;
    Ok(crypto::decrypt_aes_ctr(&data[32..], key, &iv)?.into())
}
