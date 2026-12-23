use std::sync::Arc;

use ed_projectile::projectile_sim::*;
use sb_params::{Param, ParamDef};
use sb_settings::Assets;

use super::words::Words;

const GAMES: [&str; 11] = ["DES", "DS1", "DS1R", "DS2", "DS2S", "DS3", "BB", "SDT", "ER", "AC6", "NR"];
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
        let (game, kind, file) = (GAMES[words.word() as usize], words.word() as usize, words.word() as usize);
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
                    let expected = words.bullet(|_| Some("".into()));
                    assert_eq!(text(&BulletDefinition::of(row, find_attack)), text(&expected), "{place}");
                    let ids = [attack_id(row), flight_effect(row), hit_effect(row)];
                    assert_eq!(ids, [words.int(), words.int(), words.int()], "{place}");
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
        params += 1;
    }
    // Dark Souls II has its attacks elsewhere
    assert_eq!(params, 31);
}
