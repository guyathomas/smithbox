//! The judge is an offset into a category of behavior rows. The same
//! search serves event shapes and links in the property list.
use ed_param::bank::ParamDoc;
use ed_preview::composition::Hand;
use sb_contract::ProjectType;

const NPC_BASE: i32 = 200_000_000;
const PLAYER_BASE: i32 = 100_000_000;
const VARIATION_SCALE: i32 = 1000;
/// Rows of NpcParam have the number of the character times one of these, plus a variant.
const NPC_ROW_SCALES: [i32; 3] = [10_000, 1000, 100];
/// The variations of the rows of a character, which mostly agree. A variant without rows has those of its base.
pub fn npc_variations(npcs: Option<&ParamDoc>, character: &str) -> Vec<i32> {
    let number = character.strip_prefix(['c', 'C']).filter(|digits| digits.len() == 4);
    let (Some(number), Some(npcs)) = (number.and_then(|digits| digits.parse::<i32>().ok()), npcs) else {
        return Vec::new();
    };
    let param = npcs.param();
    let field = param.columns().iter().find(|column| {
        param.field(column).is_some_and(|field| field.internal_name.eq_ignore_ascii_case("behaviorVariationId"))
    });
    let characters = [number, number / 10 * 10, number / 100 * 100];
    let places = characters.iter().flat_map(|character| NPC_ROW_SCALES.map(|scale| (*character, scale)));
    let of_place = |(character, scale): (i32, i32)| {
        let mut variations = Vec::new();
        for (index, _) in param.rows().iter().enumerate().filter(|(_, row)| row.id / scale == character) {
            let value = field.and_then(|field| param.value(index, field).ok()).and_then(|value| value.to_i32().ok());
            let value = value.unwrap_or(0);
            if !variations.contains(&value) {
                variations.push(value);
            }
        }
        variations
    };
    places.map(of_place).find(|variations| !variations.is_empty()).unwrap_or_default()
}

pub fn npc_ids(variations: &[i32], judge: i32) -> Vec<i32> {
    let first = NPC_BASE.wrapping_add(judge);
    variations.iter().map(|id| id.wrapping_mul(VARIATION_SCALE).wrapping_add(first)).collect()
}

pub fn player_ids(game: ProjectType, judge: i32, variation: Option<i32>, without_weapon: bool) -> Vec<i32> {
    let row = if matches!(game, ProjectType::ER | ProjectType::NR) && (1000..=9999).contains(&judge) {
        PLAYER_BASE * (judge / 1000) + judge % 1000
    } else {
        PLAYER_BASE.wrapping_add(judge)
    };
    let mut ids = vec![];
    if let Some(id) = variation {
        for id in [id, id / 100 * 100] {
            ids.push(row.wrapping_add(id.wrapping_mul(VARIATION_SCALE)));
        }
    }
    if variation.is_some() || without_weapon {
        ids.push(row)
    }
    ids.push(judge);
    ids
}

pub fn source_hand(behavior: Option<i32>, source: Option<i32>) -> Hand {
    let left = behavior.map_or(source == Some(2), |flags| flags & (2 | 128) != 0);
    if left {
        Hand::Left
    } else {
        Hand::Right
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weapons_have_variants_and_elden_ring_has_categories() {
        assert_eq!(player_ids(ProjectType::ER, 3551, Some(706), false), [300706551, 300700551, 300000551, 3551]);
        assert_eq!(player_ids(ProjectType::NR, 3551, None, true), [300000551, 3551]);
        assert_eq!(player_ids(ProjectType::NR, 3551, None, false), [3551]);
        assert_eq!(player_ids(ProjectType::DS3, 3551, None, true), [100003551, 3551]);
        assert_eq!(npc_ids(&[30, 7], 998), [200030998, 200007998]);
        assert_eq!(source_hand(Some(129), None), Hand::Left);
        assert_eq!(source_hand(Some(1), Some(2)), Hand::Right);
        assert_eq!(source_hand(None, Some(2)), Hand::Left);
    }
}
