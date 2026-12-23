mod common;

use common::*;
use sb_containers::{
    crypto::{self, RsaKey},
    decrypt_regulation, decrypt_sl2_file, encrypt_regulation, encrypt_sl2_file, keys, Bnd4, DcxType, Game, ReadOptions,
};
use sb_io::SoulsFile;
use std::path::Path;

fn iv() -> [u8; 16] {
    payload("noise", 16).try_into().unwrap()
}

#[test]
fn keys_match_dotnet() {
    let json = json("crypto.json");
    let ours: [(&str, &[u8]); 9] = [
        ("DS2_SAVE_KEY", &keys::DS2_SAVE_KEY),
        ("DS2S_SAVE_KEY", &keys::DS2S_SAVE_KEY),
        ("DS3_SAVE_KEY", &keys::DS3_SAVE_KEY),
        ("NR_SAVE_KEY", &keys::NR_SAVE_KEY),
        ("DS2_REGULATION_KEY", &keys::DS2_REGULATION_KEY),
        ("DS3_REGULATION_KEY", &keys::DS3_REGULATION_KEY),
        ("ER_REGULATION_KEY", &keys::ER_REGULATION_KEY),
        ("AC6_REGULATION_KEY", &keys::AC6_REGULATION_KEY),
        ("NR_REGULATION_KEY", &keys::NR_REGULATION_KEY),
    ];
    assert_eq!(json["Keys"].as_object().unwrap().len(), ours.len());
    for (name, key) in ours {
        assert_eq!(key, hex(&json["Keys"][name]), "{name}");
    }
}

#[test]
fn aes_matches_dotnet() {
    for case in cases(&json("crypto.json")["Aes"]) {
        let key = payload("text", get(&case["KeyLength"]));
        let data = payload("noise", get(&case["Length"]));
        assert_eq!(crypto::decrypt_aes_ecb(&data, &key).unwrap(), hex(&case["DecryptEcb"]));
        assert_eq!(crypto::decrypt_aes_cbc(&data, &key, &iv()).unwrap(), hex(&case["DecryptCbc"]));
        assert_eq!(crypto::decrypt_aes_ctr(&data, &key, &[0xFF; 16]).unwrap(), hex(&case["DecryptCtr"]));
        assert_eq!(crypto::encrypt_aes_ctr(&data, &key, &[0xFF; 16]).unwrap(), hex(&case["EncryptCtr"]));
    }
}

#[test]
fn encrypted_files_match_dotnet() {
    let json = json("crypto.json");
    let key = payload("text", 32);
    for case in cases(&json["ByteArrays"]) {
        let data = payload("noise", get(&case["Length"]));
        let encrypted = crypto::encrypt_byte_array(&key, &data, Some(iv())).unwrap();
        assert_eq!(encrypted, hex(&case["Encrypted"]));
        assert_eq!(crypto::decrypt_byte_array(&key, &encrypted).unwrap(), hex(&case["Decrypted"]));
        let cut = &encrypted[..encrypted.len() - 3];
        assert_eq!(crypto::decrypt_byte_array(&key, cut).unwrap(), hex(&case["CutDecrypted"]));
    }
    for case in cases(&json["Saves"]) {
        let data = payload("text", get(&case["Length"]));
        let encrypted = encrypt_sl2_file(&data, &keys::DS3_SAVE_KEY, Some(iv())).unwrap();
        assert_eq!(encrypted, hex(&case["Encrypted"]));
        assert_eq!(decrypt_sl2_file(&encrypted, &keys::DS3_SAVE_KEY).unwrap(), hex(&case["Decrypted"]));
        assert_eq!(data, hex(&case["Decrypted"]));
    }
    assert!(encrypt_sl2_file(&[0; 15], &keys::DS3_SAVE_KEY, None).is_err());
    assert!(decrypt_sl2_file(&[0; 40], &keys::DS3_SAVE_KEY).is_err());
}

#[test]
fn regulations_match_dotnet() {
    let options = ReadOptions::default();
    for case in cases(&json("regulations.json")) {
        let game: Game = get(&case["Game"]);
        let compression: DcxType = get(&case["Compression"]);
        let name = format!("{game:?} {compression:?}");
        let encrypted = hex(&case["Encrypted"]);

        let (binder, decrypted_compression) = decrypt_regulation(&encrypted, game, &options).unwrap();
        assert_eq!(decrypted_compression, get(&case["Decrypted"]), "{name}");
        assert_eq!(binder.version, case["Regulation"]["Version"], "{name}");
        let files = cases(&case["Regulation"]["Files"]);
        assert_eq!(binder.files.len(), files.len(), "{name}");
        for (file, expected) in binder.files.iter().zip(files) {
            assert_eq!(file.id, expected["ID"], "{name}");
            assert_eq!(file.name.as_deref(), expected["Name"].as_str(), "{name}");
            assert_eq!(file.flags.bits(), expected["Flags"], "{name}");
            assert_eq!(file.bytes, hex(&expected["Bytes"]), "{name}");
        }

        // Mods have regulations that aren't encrypted
        let plain = hex(&case["Plain"]);
        let (from_plain, plain_compression) = decrypt_regulation(&plain, game, &options).unwrap();
        assert_eq!(from_plain, binder, "{name}");
        assert_eq!(plain_compression, get(&case["PlainCompression"]), "{name}");

        if matches!(game, Game::Ds2 | Game::Ds2s) {
            assert!(encrypt_regulation(&binder, compression, game, None).is_err(), "{name}");
            continue;
        }
        let ours = encrypt_regulation(&binder, compression, game, Some(iv())).unwrap();
        if compression == DcxType::None {
            assert_eq!(ours, encrypted, "{name}");
        }
        assert_eq!(decrypt_regulation(&ours, game, &options).unwrap(), (binder, compression), "{name}");
    }
    assert!(decrypt_regulation(&[1; 20], Game::Ds2, &options).is_err());
    assert!(decrypt_regulation(&Bnd4::default().to_bytes().unwrap(), Game::Sdt, &options).is_err());
}

#[test]
fn rsa_matches_dotnet() {
    let json = json("rsa.json");
    for case in cases(&json) {
        let (table, name): (String, String) = (get(&case["Table"]), get(&case["Name"]));
        let pem = match table.as_str() {
            "SekiroBonusKeys" => keys::SEKIRO_BONUS_KEYS.iter().find(|key| key.0 == name).unwrap().1.into(),
            _ => {
                let game = match table.as_str() {
                    "DarkSouls3Keys" => Game::Ds3,
                    "SekiroKeys" => Game::Sdt,
                    "EldenRingKeys" => Game::Er,
                    "ArmoredCore6Keys" => Game::Ac6,
                    "NightreignKeys" => Game::Nr,
                    _ => panic!("{table}"),
                };
                keys::archive_key(&Path::new("Game").join(format!("{}.bhd", name.replace('\\', "/"))), game).unwrap()
            }
        };
        let key = RsaKey::from_pem(&pem).unwrap();
        let mut data = hex(&case["Encrypted"]);
        assert_eq!(hash(&crypto::decrypt_rsa(&data, &key).unwrap()), case["Decrypted"], "{table} {name}");

        // More than the modulus
        assert!(case["TooLargeError"].is_string());
        data[..2].fill(0xFF);
        assert!(crypto::decrypt_rsa(&data, &key).is_err(), "{table} {name}");
    }
    let ours = [
        keys::DARK_SOULS3_KEYS,
        keys::SEKIRO_KEYS,
        keys::SEKIRO_BONUS_KEYS,
        keys::ELDEN_RING_KEYS,
        keys::ARMORED_CORE6_KEYS,
        keys::NIGHTREIGN_KEYS,
    ];
    assert_eq!(cases(&json).len(), ours.iter().map(|keys| keys.len()).sum::<usize>());
    assert!(keys::archive_key(Path::new("Data9.bhd"), Game::Ds3).is_err());
    assert!(keys::archive_key(Path::new("dvdbnd0.bhd5"), Game::Ds1).is_err());
}
