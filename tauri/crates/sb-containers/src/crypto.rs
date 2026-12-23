//! AES and RSA as the games use them.

use aes::cipher::{
    block_padding::{NoPadding, Pkcs7},
    inout::InOutBuf,
    BlockDecrypt, BlockDecryptMut, BlockEncryptMut, KeyInit, KeyIvInit, StreamCipher,
};
use aes::{Aes128, Aes192, Aes256};
use base64::{engine::general_purpose::STANDARD, Engine};
use num_bigint::BigUint;
use pkcs1::{der::Decode, RsaPublicKey};
use rayon::prelude::*;
use sb_io::{Error, Result};

pub type Iv = [u8; 16];

/// Runs the code with the AES variant for the length of the key.
macro_rules! with_aes {
    ($key:expr, $aes:ident => $code:expr) => {
        match $key.len() {
            16 => {
                type $aes = Aes128;
                $code
            }
            24 => {
                type $aes = Aes192;
                $code
            }
            32 => {
                type $aes = Aes256;
                $code
            }
            length => Err(Error::invalid_operation(format!("An AES key can't be {length} bytes long."))),
        }
    };
}

fn key_error(e: impl std::fmt::Display) -> Error {
    Error::invalid_operation(format!("Invalid AES key: {e}"))
}

/// The data with zeroes up to a multiple of the block size.
fn padded(data: &[u8]) -> Vec<u8> {
    let mut padded = Vec::with_capacity(data.len().next_multiple_of(16));
    padded.extend_from_slice(data);
    padded.resize(data.len().next_multiple_of(16), 0);
    padded
}

fn check_blocks(length: usize) -> Result<()> {
    if length.is_multiple_of(16) {
        Ok(())
    } else {
        Err(Error::invalid_data(format!("AES data of {length} bytes isn't made of whole blocks.")))
    }
}

/// Decrypts whole blocks in place.
pub fn decrypt_aes_ecb_in_place(data: &mut [u8], key: &[u8]) -> Result<()> {
    check_blocks(data.len())?;
    with_aes!(key, Cipher => {
        let cipher = Cipher::new_from_slice(key).map_err(key_error)?;
        cipher.decrypt_blocks_inout(InOutBuf::from(data).into_chunks().0);
        Ok(())
    })
}

/// Data that ends within a block is padded with zeroes, so the result can be longer than the input.
pub fn decrypt_aes_ecb(data: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    let mut data = padded(data);
    decrypt_aes_ecb_in_place(&mut data, key)?;
    Ok(data)
}

/// Data that ends within a block is padded with zeroes, so the result can be longer than the input.
pub fn decrypt_aes_cbc(data: &[u8], key: &[u8], iv: &Iv) -> Result<Vec<u8>> {
    let mut data = padded(data);
    with_aes!(key, Cipher => {
        cbc::Decryptor::<Cipher>::new_from_slices(key, iv)
            .map_err(key_error)?
            .decrypt_padded_mut::<NoPadding>(&mut data)
            .map_err(|e| Error::invalid_data(e.to_string()))?;
        Ok(data)
    })
}

/// Encrypts whole blocks, without padding.
pub fn encrypt_aes_cbc(data: &[u8], key: &[u8], iv: &Iv) -> Result<Vec<u8>> {
    check_blocks(data.len())?;
    with_aes!(key, Cipher => {
        let cipher = cbc::Encryptor::<Cipher>::new_from_slices(key, iv).map_err(key_error)?;
        Ok(cipher.encrypt_padded_vec_mut::<NoPadding>(data))
    })
}

/// Data that ends within a block is padded with zeroes, so the result can be longer than the input.
pub fn decrypt_aes_ctr(data: &[u8], key: &[u8], iv: &Iv) -> Result<Vec<u8>> {
    encrypt_aes_ctr(&padded(data), key, iv)
}

/// The result has the length of the input.
pub fn encrypt_aes_ctr(data: &[u8], key: &[u8], iv: &Iv) -> Result<Vec<u8>> {
    let mut data = data.to_vec();
    with_aes!(key, Cipher => {
        ctr::Ctr128BE::<Cipher>::new_from_slices(key, iv).map_err(key_error)?.apply_keystream(&mut data);
        Ok(data)
    })
}

/// Decrypts CBC data that starts with its IV. The padding stays in the result.
pub fn decrypt_byte_array(key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let (iv, data) =
        data.split_first_chunk().ok_or_else(|| Error::invalid_data("The data is too short to be encrypted."))?;
    decrypt_aes_cbc(data, key, iv)
}

/// Encrypts to CBC data that starts with its IV, a random one unless given. Padded as PKCS #7.
pub fn encrypt_byte_array(key: &[u8], data: &[u8], iv: Option<Iv>) -> Result<Vec<u8>> {
    let iv = iv.map_or_else(random_iv, Ok)?;
    let encrypted = with_aes!(key, Cipher => {
        let cipher = cbc::Encryptor::<Cipher>::new_from_slices(key, &iv).map_err(key_error)?;
        Ok(cipher.encrypt_padded_vec_mut::<Pkcs7>(data))
    })?;
    Ok([iv.as_slice(), &encrypted].concat())
}

pub(crate) fn random_iv() -> Result<Iv> {
    let mut iv = [0; 16];
    getrandom::fill(&mut iv).map_err(|e| Error::invalid_operation(format!("No random numbers: {e}")))?;
    Ok(iv)
}

/// A public key of the RSA encrypted archive headers.
#[derive(Debug, Clone)]
pub struct RsaKey {
    modulus: BigUint,
    exponent: BigUint,
}

impl RsaKey {
    /// Reads a PKCS #1 key ("RSA PUBLIC KEY") in PEM format.
    pub fn from_pem(pem: &str) -> Result<Self> {
        let error = |e: &dyn std::fmt::Display| Error::invalid_data(format!("Failed to read the RSA key: {e}"));
        // Not with a PEM library: those refuse the line lengths and blank lines of keys copied by hand
        let base64: String = pem
            .lines()
            .skip_while(|line| !line.trim().starts_with("-----BEGIN"))
            .skip(1)
            .take_while(|line| !line.trim().starts_with("-----END"))
            .flat_map(|line| line.split_whitespace())
            .collect();
        let der = STANDARD.decode(base64).map_err(|e| error(&e))?;
        let key = RsaPublicKey::from_der(&der).map_err(|e| error(&e))?;
        let modulus = BigUint::from_bytes_be(key.modulus.as_bytes());
        let exponent = BigUint::from_bytes_be(key.public_exponent.as_bytes());
        if modulus.bits() < 9 {
            return Err(error(&"the modulus is too small"));
        }
        Ok(Self { modulus, exponent })
    }

    /// The size of an encrypted block in bytes.
    pub fn input_block_size(&self) -> usize {
        self.modulus.bits().div_ceil(8) as usize
    }

    /// The size of a decrypted block in bytes.
    pub fn output_block_size(&self) -> usize {
        ((self.modulus.bits() - 1) / 8) as usize
    }

    fn decrypt_block(&self, input: &[u8], output: &mut [u8]) -> Result<()> {
        let value = BigUint::from_bytes_be(input);
        if value >= self.modulus {
            return Err(Error::invalid_data("The data isn't encrypted with this RSA key."));
        }
        let decrypted = value.modpow(&self.exponent, &self.modulus).to_bytes_be();
        let Some(padding) = output.len().checked_sub(decrypted.len()) else {
            return Err(Error::invalid_data("A decrypted RSA block is larger than expected."));
        };
        output[padding..].copy_from_slice(&decrypted);
        Ok(())
    }
}

/// Decrypts RSA data without padding, several blocks at a time. To limit the threads it uses, call it in
/// `rayon::ThreadPool::install`.
pub fn decrypt_rsa(data: &[u8], key: &RsaKey) -> Result<Vec<u8>> {
    let (input_size, output_size) = (key.input_block_size(), key.output_block_size());
    let mut decrypted = vec![0; data.len().div_ceil(input_size) * output_size];
    data.par_chunks(input_size)
        .zip(decrypted.par_chunks_mut(output_size))
        .try_for_each(|(input, output)| key.decrypt_block(input, output))?;
    Ok(decrypted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_ivs_differ_and_round_trip() {
        let key = [3; 32];
        let first = encrypt_byte_array(&key, b"some data", None).unwrap();
        let second = encrypt_byte_array(&key, b"some data", None).unwrap();
        assert_ne!(first, second);
        assert!(decrypt_byte_array(&key, &first).unwrap().starts_with(b"some data"));
    }

    #[test]
    fn wrong_sizes_fail() {
        assert!(decrypt_aes_ecb(&[0; 16], &[0; 15]).is_err());
        assert!(decrypt_aes_ecb_in_place(&mut [0; 17], &[0; 16]).is_err());
        assert!(encrypt_aes_cbc(&[0; 17], &[0; 16], &[0; 16]).is_err());
        assert!(decrypt_byte_array(&[0; 16], &[0; 15]).is_err());
    }

    #[test]
    fn damaged_rsa_keys_fail() {
        assert!(RsaKey::from_pem("").is_err());
        assert!(RsaKey::from_pem("-----BEGIN RSA PUBLIC KEY-----\nAAAA\n-----END RSA PUBLIC KEY-----").is_err());
        assert!(RsaKey::from_pem("-----BEGIN RSA PUBLIC KEY-----\n?\n-----END RSA PUBLIC KEY-----").is_err());
    }
}
