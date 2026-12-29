//! What a session of Nightreign has in a map (`NrPlacementFilter`). The game decides when it loads a map which of its
//! assets and enemies are there:
//! - by the variation of the map. A part with -1 is in all of them.
//! - by a number that is drawn for the session, from 0 to 99. A part can name a row of `RandomAppearParam`, which says for
//!   each of them whether the part is there.
//!
//! Nothing is known of such a rule for other kinds of parts.

use std::collections::HashMap;

use sb_contract::Project;
use sb_fields::Object;
use sb_msb::MsbEntry;
use sb_params::Param;
use serde::Serialize;
use ts_rs::TS;

use super::table::{doc, Table};

/// The numbers that are drawn go from 0 to one less than this.
pub const SLOTS: usize = 100;
pub const VARIATION: &str = "EntityData.Variation";
pub const ALSO_PLUS_10: &str = "EntityData.VariationAlsoPlus10";
pub const RANDOM_APPEAR: &str = "EntityData.RandomAppearParamID";
pub const SCENARIO_KEYS: [&str; 3] =
    ["UnkA8Data.ScenarioPlacementKey0", "UnkA8Data.ScenarioPlacementKey1", "UnkA8Data.ScenarioPlacementStep"];

/// The arenas, whose variation is the target of the expedition.
const ARENAS: [&str; 4] = ["m16_00_00_00", "m16_10_00_00", "m18_00_00_00", "m19_00_00_00"];
/// The maps whose assets can also be in the variation ten higher.
const PLUS_10_MAPS: [&str; 2] = ["m16_00_00_00", "m19_00_00_00"];

/// The fields of a part that the rule looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    /// -1 is every variation.
    pub variation: i32,
    /// An asset that is also there in the variation ten higher, in the maps that allow it.
    pub also_plus_10: bool,
    /// The row of `RandomAppearParam`. 0 is none.
    pub random_appear: i32,
}

fn number(object: &dyn Object, path: &str) -> Option<i32> {
    sb_fields::get(object, path).ok()?.as_integer()?.try_into().ok()
}

impl Appearance {
    /// `None` for a part that the rule isn't for: neither an asset nor an enemy, or of another game.
    pub fn of(part: &dyn MsbEntry) -> Option<Self> {
        let is_asset = part.kind().name == "Asset";
        if !is_asset && part.kind().name != "Enemy" {
            return None;
        }
        Some(Self {
            variation: number(part, VARIATION)?,
            also_plus_10: is_asset && number(part, ALSO_PLUS_10).is_some_and(|value| value != 0),
            random_appear: number(part, RANDOM_APPEAR).unwrap_or_default(),
        })
    }

    /// The variations of the map that have the part. Empty when all have it.
    pub fn variations(&self, map: &str) -> impl Iterator<Item = i32> + use<'_> {
        let plus_10 = self.variation.checked_add(10).filter(|_| self.also_plus_10 && allows_plus_10(map));
        [self.variation].into_iter().chain(plus_10).filter(|_| self.variation >= 0)
    }

    /// Whether a session has the part. `None` for the variation or for the drawn number means any.
    pub fn is_there(
        &self,
        map: &str,
        variation: Option<i32>,
        slot: Option<usize>,
        table: Option<&RandomAppear>,
    ) -> bool {
        if variation.is_some_and(|wanted| self.variation >= 0 && !self.variations(map).any(|own| own == wanted)) {
            return false;
        }
        match (slot, table) {
            (Some(slot), Some(table)) if self.random_appear != 0 => table.is_there(self.random_appear, slot),
            _ => true,
        }
    }
}

/// The keys of a part that `ScenarioPlacementParam` has in a row (`placeScenarioId`, `conditionScenarioId`,
/// `conditionScenarioStage`). `None` unless it has all three, as the game then ignores them.
pub fn scenario_keys(part: &dyn Object) -> Option<[i32; 3]> {
    stored_scenario_keys(part).filter(|keys| !keys.contains(&-1))
}

/// The same with -1 for those that aren't set. `None` when parts of this kind have no such keys.
pub fn stored_scenario_keys(part: &dyn Object) -> Option<[i32; 3]> {
    let [first, second, step] = SCENARIO_KEYS.map(|path| number(part, path));
    Some([first?, second?, step?])
}

fn is_one_of(map: &str, maps: &[&str]) -> bool {
    maps.iter().any(|other| other.eq_ignore_ascii_case(map))
}

/// Whether the assets of a map can also be in the variation ten higher.
pub fn allows_plus_10(map: &str) -> bool {
    is_one_of(map, &PLUS_10_MAPS)
}

/// Whether a map can have another variation than 0. In all others, a part with 1 or more is never there.
pub fn has_variations(map: &str) -> bool {
    is_one_of(map, &ARENAS) || small_base_id(map).is_some_and(|id| (30..50).contains(&(id / 100)))
}

/// The number of a small base in params: 3210 for `m32_10_00_00`. `None` for a name of another form.
pub fn small_base_id(map: &str) -> Option<i32> {
    let numbers = map.strip_suffix("_00_00").filter(|_| map.len() == 12)?;
    Some(numbers.get(1..3)?.parse::<i32>().ok()? * 100 + numbers.get(4..6)?.parse::<i32>().ok()?)
}

/// The map of a small base: `m32_10_00_00` for 3210. `None` for a number that is none.
pub fn small_base_map(id: i32) -> Option<String> {
    (id > 0).then(|| format!("m{:02}_{:02}_00_00", id / 100, id % 100))
}

/// How many rows of `LotResultSmallBaseAndSpot` pick each small base with each variation. `None` without the param or
/// its fields.
pub fn lot_counts(project: &Project) -> Option<HashMap<(i32, i32), usize>> {
    let table = Table::of(project, super::sites::SITES, ["smallBaseMapId", "variationId"])?;
    let mut counts = HashMap::new();
    for (_, [base, variation]) in table.rows() {
        *counts.entry((base, variation)).or_default() += 1;
    }
    Some(counts)
}

/// `RandomAppearParam`: for which of the numbers a part is there. Of rows with the same id the first one counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RandomAppear {
    /// In the order of the param, with a bit for each number.
    rows: Vec<(i32, u128)>,
    places: HashMap<i32, usize>,
}

impl RandomAppear {
    /// `None` when the project has no such param.
    pub fn of(project: &Project) -> Option<Self> {
        Some(Self::new(doc(project, "RandomAppearParam")?.param()))
    }

    pub fn new(param: &Param) -> Self {
        let slot = |name: &str| {
            let (start, number) = name.split_at_checked(4)?;
            number.parse().ok().filter(|slot: &usize| start.eq_ignore_ascii_case("slot") && *slot < SLOTS)
        };
        let columns = param.columns().iter();
        let columns: Vec<_> =
            columns.filter_map(|column| Some((slot(&param.field(column)?.internal_name)?, column))).collect();
        let mut table = Self::default();
        for (index, row) in param.rows().iter().enumerate() {
            if table.places.contains_key(&row.id) {
                continue;
            }
            let is_set = |column| param.value(index, column).and_then(|value| value.to_i32()).is_ok_and(|bit| bit != 0);
            let bits = columns.iter().filter(|(_, column)| is_set(column)).fold(0, |bits, (slot, _)| bits | 1 << slot);
            table.places.insert(row.id, table.rows.len());
            table.rows.push((row.id, bits));
        }
        table
    }

    fn bits(&self, row: i32) -> Option<u128> {
        Some(self.rows[*self.places.get(&row)?].1)
    }

    /// Whether a part with a row is there when a number is drawn. With a row that is missing it always is.
    pub fn is_there(&self, row: i32, slot: usize) -> bool {
        self.bits(row).is_none_or(|bits| slot < SLOTS && bits >> slot & 1 == 1)
    }

    /// How many of the numbers a row has. `None` when it is missing.
    pub fn count(&self, row: i32) -> Option<u32> {
        self.bits(row).map(u128::count_ones)
    }

    /// The first row that has exactly the numbers that this one hasn't.
    pub fn complement(&self, row: i32) -> Option<i32> {
        let wanted = !self.bits(row)? & ((1 << SLOTS) - 1);
        self.rows.iter().find(|(_, bits)| *bits == wanted).map(|(id, _)| *id)
    }
}
