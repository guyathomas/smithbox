use crate::crypto::{self, Iv};
use md5::{Digest, Md5};
use sb_io::{Error, Result};

/// Decrypts a file inside an SL2 save. The checksum isn't verified, and the padding stays in the result.
pub fn decrypt_sl2_file(encrypted: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    let (iv, data) = encrypted
        .get(16..)
        .and_then(|data| data.split_first_chunk())
        .ok_or_else(|| Error::invalid_data("The save file entry is too short to be encrypted."))?;
    if data.len() % 16 != 0 {
        return Err(Error::invalid_data(format!("A save file entry of {} bytes isn't encrypted.", encrypted.len())));
    }
    crypto::decrypt_aes_cbc(data, key, iv)
}

/// Encrypts a file for an SL2 save, whose size must be a multiple of 16. The IV is random unless given.
pub fn encrypt_sl2_file(decrypted: &[u8], key: &[u8], iv: Option<Iv>) -> Result<Vec<u8>> {
    let iv = iv.map_or_else(crypto::random_iv, Ok)?;
    let encrypted = [iv.as_slice(), &crypto::encrypt_aes_cbc(decrypted, key, &iv)?].concat();
    Ok([Md5::digest(&encrypted).as_slice(), &encrypted].concat())
}
