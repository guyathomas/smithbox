//! Files that are cut or have wrong bytes: they are refused, or can be shown and changed like any other.

use crate::older::{damaged, edit};
use crate::structure::change;
use crate::support::Rng;
use crate::text::{self, all_actions, exits, whole};
use crate::{file, make, schema, GAMES};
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
    let (actions, exits) = (all_actions(&effect), exits(&whole(&effect)));
    edit::try_all(rng, &mut effect, &actions, &exits);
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
            readable += usize::from(use_all(&damaged(&bytes, &mut rng), &mut rng));
        }
    }
    assert!(readable > 500, "{readable}");
}
