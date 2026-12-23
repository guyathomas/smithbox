//! Files that are cut or have wrong bytes: they are refused, or can be shown and changed like any other.

use crate::structure::change;
use crate::support::Rng;
use crate::text::{self, actions, whole};
use crate::{edit, file, make, schema, GAMES};
use sb_fx::ffxdlse::FfxDlse;
use sb_fxmodel::fx_model::{self, usage, DlseEffect, DlseTemplates, FxEffect};
use sb_io::SoulsFile;

/// Does everything with an effect that can be done. Gives whether it could be read.
fn use_all(bytes: &[u8], rng: &mut Rng) -> bool {
    let Ok(file) = FfxDlse::from_bytes_with(bytes, rng.below(2) == 0) else { return false };
    let mut templates = DlseTemplates::new(file.format);
    let has_templates = templates.add(&file).is_ok();
    let mut dlse = DlseEffect::new(file, schema(), GAMES[rng.below(3)]);
    let mut effect = FxEffect::from(dlse.clone());
    if effect.root().is_none() {
        fx_model::flatten(&effect);
        return true;
    }
    text::effect(&effect);
    fx_model::flatten(&effect);
    usage::resources(&effect);
    usage::targets(&effect);

    let first = effect.to_bytes();
    let all: Vec<_> = whole(&effect).iter().flat_map(|one| actions(&effect, one)).collect();
    for _ in 0..4 {
        let action = all[rng.below(all.len())];
        let count = effect.values(action).unwrap().len();
        if count > 0 {
            let before = effect.snapshot(action).unwrap();
            let index = rng.below(count);
            edit::value(rng, &mut effect, action, index);
            effect.restore(&before).unwrap();
        }
    }
    let states = effect.states();
    for state in &states {
        for exit in &state.transitions {
            let before = effect.snapshot(exit.id).unwrap();
            edit::exit(rng, &mut effect, exit.id, states.len());
            effect.restore(&before).unwrap();
        }
    }
    // A damaged file can be one that can't be written
    if let Ok(first) = first {
        assert_eq!(effect.to_bytes().unwrap(), first);
        if has_templates {
            (0..6).for_each(|_| _ = change(&mut dlse, &templates, rng));
        }
    }
    dlse.complete_lists();
    dlse.retarget_calls(1, 2);
    let mut effect = FxEffect::from(dlse);
    effect.set_effect_id(5);
    if let Ok(bytes) = effect.to_bytes() {
        effect.restore_file(&bytes).unwrap();
    }
    true
}

#[test]
fn damaged_files_do_no_harm() {
    let mut rng = Rng(99);
    let mut readable = 0;
    let names = ["ffxdlse-des_random3", "ffxdlse-ds2_all_types", "ffxdlse-des_wrapper", "ffxdlse-des_wrapper_nested"];
    let files = names.map(file).into_iter().chain((0..12).map(make::random));
    for file in files {
        let bytes = file.to_bytes().unwrap();
        for _ in 0..250 {
            let mut bytes = bytes.clone();
            for _ in 0..rng.below(4) + 1 {
                let index = rng.below(bytes.len());
                bytes[index] =
                    if rng.below(2) == 0 { rng.next() as u8 } else { [0, 1, 0x7F, 0x80, 0xFF][rng.below(5)] };
            }
            if rng.below(8) == 0 {
                bytes.truncate(rng.below(bytes.len()));
            }
            readable += usize::from(use_all(&bytes, &mut rng));
        }
    }
    assert!(readable > 500, "{readable}");
}
