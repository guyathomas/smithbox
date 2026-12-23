use std::sync::Arc;

use ed_projectile::projectile_sim::*;
use sb_contract::ProjectType as Game;
use sb_params::{Param, ParamDef, Value};
use sb_settings::Assets;

use super::words::Words;

/// The last two have bullets that the editor can't read.
const GAMES: [(&str, Game); 13] = [
    ("DES", Game::DES),
    ("DS1", Game::DS1),
    ("DS1R", Game::DS1R),
    ("DS2", Game::DS2),
    ("DS2S", Game::DS2S),
    ("DS3", Game::DS3),
    ("BB", Game::BB),
    ("SDT", Game::SDT),
    ("ER", Game::ER),
    ("AC6", Game::AC6),
    ("NR", Game::NR),
    ("DB", Game::DB),
    ("DB_NT", Game::DB_NT),
];
const FILES: [&[&str]; 3] = [
    &["Bullet.xml", "BulletParam.xml", "BULLET_PARAM.xml"],
    &["AtkParam.xml"],
    &["Magic.xml", "MagicParam.xml", "SPELL_PARAM.xml"],
];
const ROWS: usize = 12;

/// NaN is equal to itself here, whichever it is.
fn text(value: &impl std::fmt::Debug) -> String {
    format!("{value:#?}")
}

#[test]
fn rows_of_every_game_are_read_as_in_csharp() {
    let mut words = Words::open("rows.bin");
    let mut params = 0;
    while !words.is_empty() {
        let ((game, project_type), kind, file) =
            (GAMES[words.word() as usize], words.word() as usize, words.word() as usize);
        let name = FILES[kind][file];
        let xml = std::fs::read(Assets::path("PARAM").join(format!("{game}/Defs/{name}"))).unwrap();
        let mut param =
            Param::from_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), false, u64::MAX).unwrap();
        let size = words.word();
        assert_eq!(param.row_size(), Some(size), "{game} {name}");
        for index in 0..ROWS {
            param.add_row(param.new_row(1000 + index as i32, Some(String::new()))).unwrap();
            param.set_row_data(index, &words.bytes(size as usize)).unwrap();
            let row = ParamRow::new(&param, index).unwrap();
            let place = format!("{game} {name}, row {index}");
            match kind {
                0 => {
                    let find_attack = |id| {
                        let flat = AttackDamage::ONE;
                        let attack =
                            AttackDefinition { row_id: id, flat, correction: AttackDamage::default(), radius: 0.0 };
                        (id % 3 != 0).then_some(attack)
                    };
                    assert_eq!(BulletDefinition::is_readable(row), words.flag(), "{place}");
                    let mut expected = words.bullet(|_| Some("".into()));
                    let mut ids = [words.int(), words.int(), words.int()];
                    if game == "DS3" {
                        // C# doesn't know the names that these have there
                        let field = |name: &str| param.value(index, param.column(name).unwrap()).unwrap();
                        let id = |name| match field(name) {
                            Value::I32(id) => id,
                            other => panic!("{other:?}"),
                        };
                        assert_eq!((ids[1], ids[2], expected.damage_falloff.magic), (-1, -1, 0.0));
                        expected.damage_falloff.magic = field("magicDamageDamp").to_f32().unwrap() / 100.0;
                        ids = [ids[0], id("sfxIdBullet"), id("sfxIdHit")];
                    }
                    assert_eq!(text(&BulletDefinition::of(row, find_attack)), text(&expected), "{place}");
                    assert_eq!([attack_id(row), flight_effect(row), hit_effect(row)], ids, "{place}");
                    let children: Vec<_> = child_bullets(row).into_iter().map(|(_, id)| id).collect();
                    assert_eq!(children, words.list(), "{place}");
                }
                1 => assert_eq!(text(&Some(AttackDefinition::of(row))), text(&words.attack()), "{place}"),
                _ => {
                    let bullets: Vec<_> =
                        spell_bullets(row).iter().flat_map(|bullet| [bullet.id, bullet.slot.0]).collect();
                    assert_eq!(bullets, words.list(), "{place}");
                    assert_eq!(cast_bullets(row, false), words.list(), "{place}");
                    assert_eq!(cast_bullets(row, true), words.list(), "{place}");
                }
            }
        }
        if kind == 0 {
            let is_known = !game.starts_with("DB");
            let expected = SetupFields {
                fixed_emit_radius: ["DES", "DS1", "DS1R", "BB"].contains(&game),
                emitter_duration: is_known && !game.starts_with("DS2"),
                distance_scale: is_known && !game.starts_with("DS2"),
                distance_up_effect: ["ER", "NR"].contains(&game),
            };
            assert_eq!(SetupFields::of(project_type, Some(&param)), expected, "{game}");
        }
        params += 1;
    }
    // Dark Souls II has its attacks elsewhere
    assert_eq!(params, 37);
}
