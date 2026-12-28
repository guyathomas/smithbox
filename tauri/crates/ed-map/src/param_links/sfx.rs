//! Object/asset effect slots, shared by the map inspector and viewport.
//! ModelSfxParam uses a different row stride to AssetModelSfxParam.
use crate::session::OpenMap;
use ed_param::bank::ParamBanks;
use sb_contract::{Project, ProjectType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub slot: u8,
    pub effect: i32,
    pub dummy: i32,
}

pub fn table(game: ProjectType) -> Option<&'static str> {
    match game {
        ProjectType::DS3 | ProjectType::SDT => Some("ModelSfxParam"),
        ProjectType::ER | ProjectType::NR => Some("AssetModelSfxParam"),
        _ => None,
    }
}

pub fn row(game: ProjectType, model: &str, relative: i32) -> Option<i32> {
    let stride = match game {
        ProjectType::DS3 | ProjectType::SDT => 10,
        ProjectType::ER | ProjectType::NR => 1000,
        _ => return None,
    };
    if relative < 0 {
        return None;
    }
    let mut n = 0i32;
    let mut count = 0;
    for digit in model.bytes().filter(u8::is_ascii_digit) {
        count += 1;
        if count >= 10 {
            return None;
        }
        n = n * 10 + i32::from(digit - b'0');
    }
    if count == 0 {
        return None;
    }
    n.checked_mul(stride)?.checked_add(relative)
}

pub fn relative(map: &OpenMap, id: u32) -> Option<i32> {
    let obj = map.fields(id)?;
    for name in [
        "AssetSfxParamRelativeID",
        "ModelSfxParamRelativeID",
        "ModelSfxParamRelativeIDs[0]",
        "AssetSfxParamRelativeIDs[0]",
    ] {
        if let Ok(value) = sb_fields::get(obj, name) {
            return i32::try_from(value.as_integer()?).ok();
        }
    }
    None
}

pub fn effects(p: &Project, game: ProjectType, row: i32) -> Option<Vec<Slot>> {
    let param = p.parts.get::<ParamBanks>().ok()?.primary.get(table(game)?)?.param();
    let index = param.index_of_id(row)?;
    let cell = |name: &str| {
        let col = param
            .columns()
            .iter()
            .find(|c| param.field(c).is_some_and(|f| f.internal_name.eq_ignore_ascii_case(name)))?;
        param.value(index, col).ok()?.to_i32().ok()
    };
    Some(slots(cell))
}

fn slots(cell: impl Fn(&str) -> Option<i32>) -> Vec<Slot> {
    (0..8)
        .filter_map(|slot| {
            let effect = cell(&format!("sfxId_{slot}")).filter(|e| *e > 0)?;
            let dummy = cell(&format!("dmypolyId_{slot}")).unwrap_or(-1);
            Some(Slot { slot, effect, dummy })
        })
        .collect()
}

#[test]
fn model_number_uses_every_ascii_digit_and_never_wraps() {
    use ProjectType::*;
    assert_eq!(row(ER, "AEG099_123", 19), Some(99_123_019));
    assert_eq!(row(NR, "aeg001_002", 0), Some(1_002_000));
    assert_eq!(row(SDT, "o00123", 1), Some(1231));
    assert_eq!(row(DS3, "o00123", 0), Some(1230));
    assert_eq!(row(AC6, "AEG099_123", 0), None);
    assert_eq!(row(ER, "asset", 0), None);
    assert_eq!(row(ER, "a9", -1), None);
    assert_eq!(row(ER, "o0000000001", 0), None);
    assert_eq!(row(NR, "o999999999", 0), None);
}

#[test]
fn slots_keep_their_original_index_and_missing_dummy_means_model_origin() {
    let result = slots(|key| match key {
        "sfxId_0" => Some(-1),
        "sfxId_1" => Some(0),
        "sfxId_2" | "sfxId_7" | "sfxId_8" => Some(200),
        "dmypolyId_2" => Some(500),
        _ => None,
    });
    assert_eq!(result, [Slot { slot: 2, effect: 200, dummy: 500 }, Slot { slot: 7, effect: 200, dummy: -1 }]);
}
