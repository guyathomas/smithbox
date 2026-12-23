//! Files that are cut or have wrong bytes: they are refused, or can be shown and changed like any other.

use crate::support::{edit, fxr_schema, Rng};
use crate::{action_ids, file, game_of, text};
use sb_fxmodel::fx_model::{self, usage, FxEffect, FxrEffect};

fn use_all(bytes: &[u8], name: &str, rng: &mut Rng) -> bool {
    let game = game_of(name);
    let Ok(effect) = FxrEffect::from_bytes(bytes, fxr_schema(), game) else { return false };
    let actions = action_ids(&effect);
    let mut effect = FxEffect::from(effect);
    text::effect(&effect);
    fx_model::flatten(&effect);
    usage::resources(&effect);
    usage::targets(&effect);
    let first = effect.to_bytes();
    for _ in 0..4.min(actions.len()) {
        let action = actions[rng.below(actions.len())];
        let count = effect.values(action).unwrap().len();
        if count > 0 {
            let before = effect.snapshot(action).unwrap();
            let index = rng.below(count);
            edit(rng, &mut effect, action, index, game);
            effect.restore(&before).unwrap();
        }
    }
    let _ = effect.to_bytes();
    // A damaged file can be one that can't be written
    if let Ok(first) = first {
        assert_eq!(effect.to_bytes().unwrap(), first);
    }
    true
}

#[test]
fn damaged_files_do_no_harm() {
    let mut rng = Rng(99);
    let mut readable = 0;
    for name in ["small_DS3", "small_ER", "small_NR", "modifiers_AC6", "shared_ER", "view_DS3"] {
        let bytes = file(name);
        for _ in 0..150 {
            let mut bytes = bytes.clone();
            for _ in 0..rng.below(4) + 1 {
                let index = rng.below(bytes.len());
                bytes[index] =
                    if rng.below(2) == 0 { rng.next() as u8 } else { [0, 1, 0x7F, 0x80, 0xFF][rng.below(5)] };
            }
            if rng.below(8) == 0 {
                bytes.truncate(rng.below(bytes.len()));
            }
            readable += usize::from(use_all(&bytes, name, &mut rng));
        }
    }
    assert!(readable > 300, "{readable}");
}
