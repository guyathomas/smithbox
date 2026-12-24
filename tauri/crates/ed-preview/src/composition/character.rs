use std::sync::Arc;

use ed_param::bank::{Bank, ParamBanks, ParamDoc};
use sb_containers::ReadOptions;
use sb_contract::{Project, ProjectType, Result};
use sb_project::locators::{textures, ResourceDescriptor};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_settings::Settings;

use super::appearance::{Appearance, CharacterPart, Hand, Loadout, Masks, Outfit, Sex, Slot, MASK_COUNT};
use super::face::Faces;
use super::files::{model_number, Body, CharacterFiles, PartNames};
use super::row::FieldRow;

/// The character that is put together from parts.
pub const COMPOSITE_MODEL: &str = "c0000";

const PROTECTORS: &str = "EquipParamProtector";
const WEAPONS: &str = "EquipParamWeapon";
const BODY_PREFIX: &str = "fc_";
const MODEL_ID: &str = "equipModelId";

/// The slots of armor, with the field of [`PROTECTORS`] that is set for what goes there.
const ARMOR: [(Slot, &str); 4] =
    [(Slot::Head, "headEquip"), (Slot::Body, "bodyEquip"), (Slot::Arms, "armEquip"), (Slot::Legs, "legEquip")];

pub fn is_composite(model: &str) -> bool {
    model.eq_ignore_ascii_case(COMPOSITE_MODEL)
}

/// Whether what a character is made of depends on a property of a map part.
pub fn is_appearance_property(name: &str) -> bool {
    matches!(name, "CharaInitID" | "CharaInitParamId")
}

/// Finds the models that characters are made of, in the params and files of a project.
///
/// The first question about weapons reads the skeleton of `c0000`, so ask it in a task.
#[derive(Clone)]
pub struct Characters<'a> {
    pub(super) model: &'a ProjectModel,
    params: Option<&'a Bank>,
    pub(super) files: &'a CharacterFiles,
    pub(super) options: ReadOptions,
    pub(super) names: Arc<PartNames>,
}

impl<'a> Characters<'a> {
    /// Without `params` all characters are bare.
    pub fn new(
        model: &'a ProjectModel,
        params: Option<&'a Bank>,
        files: &'a CharacterFiles,
        options: ReadOptions,
    ) -> Self {
        Self { model, params, files, options, names: files.parts(model) }
    }

    /// Of an open project, with its own params if they are loaded.
    pub fn of(project: &'a Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let params = project.parts.get::<ParamBanks>().ok().map(|banks| &banks.primary);
        let settings = project.shared.get::<Settings>();
        let options = read_options(containers_game(model.descriptor.project_type)?, &settings);
        Ok(Self::new(model, params, project.parts.get()?, options))
    }

    /// The faces of the same project.
    pub fn faces(&self) -> Faces<'a> {
        Faces::new(self.clone())
    }

    pub(super) fn game(&self) -> ProjectType {
        self.model.descriptor.project_type
    }

    pub(super) fn body(&self) -> &'a Body {
        self.files.body(self.model, &self.options)
    }

    pub fn param(&self, name: &str) -> Option<&'a ParamDoc> {
        self.params?.get(name)
    }

    /// The first row of a param with an ID. Negative IDs mean none.
    pub fn row(&self, param: &str, id: i32) -> Option<FieldRow<'a>> {
        if id < 0 {
            return None;
        }
        FieldRow::with_id(self.param(param)?, id)
    }

    /// Dark Souls has the bare body in the slots of the armor, which takes its place. The later games have one body under all
    /// armor, which counts as a face model.
    fn has_split_body(&self) -> bool {
        matches!(self.game(), ProjectType::DS1 | ProjectType::DS1R)
    }

    /// What a row of `CharaInitParam` wears. A row that isn't there gives the bare body. `sex` is that of the body, if it isn't to
    /// be the row's own.
    pub fn of_row(&self, chara_init: i32, sex: Option<Sex>) -> Appearance {
        let row = self.row("CharaInitParam", chara_init);
        let is_male = |row: FieldRow| row.int("npcPlayerSex") == 1;
        let sex = sex.unwrap_or(if row.is_none_or(is_male) { Sex::Male } else { Sex::Female });
        let mut parts: Vec<_> = self.first(body_names(sex)).into_iter().collect();
        let Some(row) = row else {
            parts.extend([Slot::Body, Slot::Arms, Slot::Legs].into_iter().filter_map(|slot| self.bare_slot(slot, sex)));
            return Appearance { parts, ..Appearance::default() };
        };

        let mut masks = vec![true; MASK_COUNT];
        let mut head = None;
        let slots: [(Slot, &[&str]); 4] = [
            (Slot::Head, &["equip_Helm"]),
            (Slot::Body, &["equip_Armer", "equip_Armor"]),
            (Slot::Arms, &["equip_Gaunt"]),
            (Slot::Legs, &["equip_Leg"]),
        ];
        for (slot, fields) in slots {
            let field = fields.iter().find(|field| row.has(field));
            let Some(armor) = field.and_then(|field| self.equipment(PROTECTORS, row.int(field))) else {
                parts.extend(self.bare_slot(slot, sex));
                continue;
            };
            hide_masks(armor, &mut masks, Some(sex));
            if armor.int(MODEL_ID) <= 0 {
                parts.extend(self.bare_slot(slot, sex));
            } else if let Some(name) = self.protector_model(armor, slot, sex) {
                if name.starts_with(BODY_PREFIX) {
                    head = Some(name.clone());
                }
                parts.push(CharacterPart::worn(name));
            }
        }
        use_head(&mut parts, head.as_deref());

        for (field, hand) in [("equip_Wep_Right", Hand::Right), ("equip_Wep_Left", Hand::Left)] {
            let Some(weapon) = self.equipment(WEAPONS, row.int(field)) else { continue };
            let id = weapon.int(MODEL_ID);
            let name = format!("wp_a_{id:04}");
            if id > 0 && self.names.has(&name) {
                parts.push(CharacterPart { hand: Some(hand), weapon: Some(weapon.id()), ..CharacterPart::worn(name) });
            }
        }
        Appearance { parts, masks: Some(masks), head }
    }

    /// Models that were chosen one by one.
    pub fn of_loadout(&self, loadout: &Loadout) -> Appearance {
        let sex = loadout.sex;
        let mut parts: Vec<_> = self.first(body_names(sex)).into_iter().collect();
        let mut masks = vec![true; MASK_COUNT];
        for slot in Slot::ALL {
            match (loadout.parts.get(&slot).filter(|name| self.names.has(name)), slot.hand()) {
                (Some(name), Some(hand)) => parts.push(self.weapon(name, hand)),
                (Some(name), None) => {
                    parts.push(CharacterPart::worn(name));
                    if let Some(armor) = self.first_protector(slot, name) {
                        hide_masks(armor, &mut masks, Some(sex));
                    }
                }
                (None, _) => parts.extend(self.bare_slot(slot, sex)),
            }
        }
        Appearance { parts, masks: Some(masks), head: None }
    }

    /// A character of a sex with other models on it, such as those of a [face](Faces::parts). They are skinned to it like the body.
    pub fn with_parts<'n>(&self, sex: Sex, extra: impl IntoIterator<Item = &'n str>, outfit: Outfit<'_>) -> Appearance {
        let mut worn = match outfit {
            Outfit::Bare => self.bare(sex),
            Outfit::Wears(appearance) => self.wear(appearance, sex),
        };
        // A body among them, as faces of Dark Souls III have, takes the place of the other
        let mut body = None;
        for name in extra {
            let is_part = self.names.has(name);
            if is_part && body.is_none() && name.starts_with(BODY_PREFIX) {
                body = Some(name);
            }
            if worn.parts.iter().any(|part| part.name == name) {
                continue;
            }
            if is_part {
                worn.parts.push(CharacterPart::worn(name));
            } else if let Some(container) = self.faces().container(name) {
                worn.parts.push(CharacterPart { container: Some(container), ..CharacterPart::worn(name) });
            }
        }
        if worn.head.is_none() {
            use_head(&mut worn.parts, body);
        }
        worn
    }

    /// An outfit, with the masks of the bare character in the slots that it leaves empty: hair has a variant for each shape of
    /// helmet, and the row of the bare head hides all but the full one.
    fn wear(&self, outfit: &Appearance, sex: Sex) -> Appearance {
        let mut worn = outfit.clone();
        let is_armor = |part: &CharacterPart, slot: Slot| {
            let rest = part.name.strip_prefix(slot.prefix()).filter(|_| part.hand.is_none());
            // Not the bare body that Dark Souls has there
            rest.is_some_and(|rest| rest.starts_with('_') && !rest.ends_with("_0000"))
        };
        let is_empty = |slot: &Slot| {
            let has_armor = worn.parts.iter().any(|part| is_armor(part, *slot));
            !has_armor && !(*slot == Slot::Head && worn.head.is_some())
        };
        let empty: Vec<_> = ARMOR.into_iter().map(|(slot, _)| slot).filter(is_empty).collect();
        let mut masks = worn.masks.take().unwrap_or_else(|| vec![true; MASK_COUNT]);
        self.hide_bare_masks(&mut masks, &empty, Some(sex));
        Appearance { masks: Some(masks), ..worn }
    }

    /// The bare body. In Sekiro, where the head armor is the face, the character wears its own clothes.
    fn bare(&self, sex: Sex) -> Appearance {
        let mut parts: Vec<_> = self.first(body_names(sex)).into_iter().collect();
        parts.extend([Slot::Body, Slot::Arms, Slot::Legs].into_iter().filter_map(|slot| self.bare_slot(slot, sex)));
        if let Some(masks) = self.bare_masks(Some(sex)) {
            return Appearance { parts, masks: Some(masks), head: None };
        }
        let Some(outfit) = self.default_outfit(sex) else { return Appearance { parts, ..Appearance::default() } };
        let mut masks = vec![true; MASK_COUNT];
        let mut head = None;
        for (slot, row) in outfit {
            hide_masks(row, &mut masks, Some(sex));
            if let Some(name) = self.protector_model(row, slot, sex) {
                if name.starts_with(BODY_PREFIX) {
                    head = Some(name.clone());
                }
                parts.push(CharacterPart::worn(name));
            }
        }
        use_head(&mut parts, head.as_deref());
        Appearance { parts, masks: Some(masks), head }
    }

    /// What is shown of a character that wears nothing: the rows of armor for one slot each and without a model say so, such as
    /// 10000 (Head) in Elden Ring. `None` if the game has no such rows.
    pub fn bare_masks(&self, sex: Option<Sex>) -> Option<Masks> {
        let mut masks = vec![true; MASK_COUNT];
        self.hide_bare_masks(&mut masks, &ARMOR.map(|(slot, _)| slot), sex).then_some(masks)
    }

    /// False if the game has no rows for that.
    fn hide_bare_masks(&self, masks: &mut Masks, slots: &[Slot], sex: Option<Sex>) -> bool {
        let Some(rows) = self.protectors() else { return false };
        let mut found = false;
        for (slot, field) in ARMOR.into_iter().filter(|(slot, _)| slots.contains(slot)) {
            let is_bare = |row: &FieldRow| {
                let is_other = |(other, field): &(Slot, &str)| *other != slot && row.int(field) != 0;
                row.int(MODEL_ID) == 0 && row.int(field) != 0 && !ARMOR.iter().any(is_other)
            };
            if let Some(row) = rows.clone().find(is_bare) {
                hide_masks(row, masks, sex);
                found = true;
            }
        }
        found
    }

    /// Of a game in which the head armor is the face, the first row with a model for each slot: in Sekiro 100000 to 103000, Wolf's.
    /// In the others the first rows are only the first armor, so they have none.
    fn default_outfit(&self, sex: Sex) -> Option<Vec<(Slot, FieldRow<'a>)>> {
        let rows = self.protectors()?;
        let first = |field| rows.clone().find(|row| row.int(field) != 0 && row.int(MODEL_ID) > 0);
        let outfit: Vec<_> = ARMOR.into_iter().filter_map(|(slot, field)| Some((slot, first(field)?))).collect();
        let (slot, row) = *outfit.first().filter(|(slot, _)| *slot == Slot::Head)?;
        self.protector_model(row, slot, sex)?.starts_with(BODY_PREFIX).then_some(outfit)
    }

    /// The rows of armor, if they have models.
    fn protectors(&self) -> Option<impl Iterator<Item = FieldRow<'a>> + Clone> {
        let param = self.param(PROTECTORS)?.param();
        FieldRow::new(param, 0)?.has(MODEL_ID).then(|| FieldRow::all(param))
    }

    /// The model of a row of armor in a slot. If there is no head with the number of a row for the head, it is that of a face.
    fn protector_model(&self, armor: FieldRow, slot: Slot, sex: Sex) -> Option<String> {
        let id = armor.int(MODEL_ID);
        if id <= 0 {
            return None;
        }
        let own = sex.letter();
        let letters: &[char] = match armor.int("equipModelGender") {
            // For everyone
            0 => &['a', 'm'],
            1 => &['m'],
            2 => &['f'],
            // One for each
            3 => &[own, 'm'],
            // Dark Souls III has almost all of its armor only as that of men
            _ => &['m', own, 'a'],
        };
        let named = |prefix| letters.iter().map(move |letter| format!("{prefix}_{letter}_{id:04}"));
        let mut names: Vec<_> = named(slot.prefix()).collect();
        if slot == Slot::Head {
            // Never one of the bodies
            let bodies = body_names(sex);
            names.extend(named("fc").filter(|name| !bodies.contains(name)));
        }
        names.into_iter().find(|name| self.names.has(name))
    }

    fn bare_slot(&self, slot: Slot, sex: Sex) -> Option<CharacterPart> {
        if !self.has_split_body() || !matches!(slot, Slot::Body | Slot::Arms | Slot::Legs) {
            return None;
        }
        let prefix = slot.prefix();
        self.first([format!("{prefix}_{}_0000", sex.letter()), format!("{prefix}_m_0000")])
    }

    fn first(&self, names: impl IntoIterator<Item = String>) -> Option<CharacterPart> {
        names.into_iter().find(|name| self.names.has(name)).map(CharacterPart::worn)
    }

    /// Upgraded equipment has the ID of a row that isn't there, which goes on from that of the item.
    fn equipment(&self, param: &str, id: i32) -> Option<FieldRow<'a>> {
        if id <= 0 {
            return None;
        }
        [id, id - id % 100, id - id % 10000].into_iter().find_map(|id| self.row(param, id))
    }

    /// The models that fit in a slot.
    pub fn slot_models(&self, slot: Slot) -> Vec<String> {
        let fits = |name: &&String| model_number(name, slot.prefix()).is_some();
        let mut names: Vec<_> = self.names.all.iter().filter(fits).cloned().collect();
        names.sort_unstable();
        names
    }

    /// A weapon in a hand. How it is held depends on its row, so it gets that of the first weapon with this model.
    pub fn weapon(&self, name: &str, hand: Hand) -> CharacterPart {
        let weapon = self.first_weapon(name).map(FieldRow::id);
        CharacterPart { hand: Some(hand), weapon, ..CharacterPart::worn(name) }
    }

    /// The name of the first weapon that has a model.
    pub fn weapon_name(&self, model: &str) -> Option<&'a str> {
        self.first_weapon(model)?.name().filter(|name| !name.is_empty())
    }

    fn first_weapon(&self, model: &str) -> Option<FieldRow<'a>> {
        let id = last_number(model)?;
        FieldRow::all(self.param(WEAPONS)?.param()).find(|row| row.int(MODEL_ID) == id)
    }

    /// Says what a model covers.
    fn first_protector(&self, slot: Slot, model: &str) -> Option<FieldRow<'a>> {
        let id = last_number(model)?;
        let (_, field) = ARMOR.into_iter().find(|(other, _)| *other == slot)?;
        FieldRow::all(self.param(PROTECTORS)?.param()).find(|row| row.int(MODEL_ID) == id && row.int(field) != 0)
    }

    /// The textures that bodies and faces share, if the game has a file for them.
    pub fn common_textures(&self) -> Option<ResourceDescriptor> {
        let textures = textures::common_textures("common_body");
        let file = textures.container(self.model)?;
        self.model.files.fs().exists(&file).then_some(textures)
    }
}

/// The models of bodies, the best first.
fn body_names(sex: Sex) -> [String; 4] {
    let own = sex.letter();
    [format!("fc_{own}_0100"), format!("fc_{own}_0000"), "fc_m_0100".to_owned(), "fc_m_0000".to_owned()]
}

/// A face model that was chosen takes the place of the body's own.
fn use_head(parts: &mut Vec<CharacterPart>, head: Option<&str>) {
    let Some(head) = head else { return };
    parts.retain(|part| part.hand.is_some() || part.name == head || !part.name.starts_with(BODY_PREFIX));
}

fn last_number(name: &str) -> Option<i32> {
    name.get(name.len().checked_sub(4)?..)?.parse().ok()
}

/// Hides what a row of armor covers, on everything that is worn. A field says 1 for all, 2 only for men and 3 only for women.
/// Without a sex those are covered too.
///
/// The fields are `invisibleFlag01`, in Elden Ring `invisibleFlag_SexVer01`, and in Dark Souls III `Mask1`.
fn hide_masks(armor: FieldRow, masks: &mut Masks, sex: Option<Sex>) {
    for (name, hides) in armor.ints().filter(|(_, hides)| *hides != 0) {
        let Some(shown) = mask_of(name).and_then(|mask| masks.get_mut(mask)) else { continue };
        if !matches!((hides, sex), (2, Some(Sex::Female)) | (3, Some(Sex::Male))) {
            *shown = false;
        }
    }
}

fn mask_of(field: &str) -> Option<usize> {
    let name = field.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_flag = ["invisibleFlag", "invisibleFlag_SexVer", "Mask"].iter().any(|flag| name.eq_ignore_ascii_case(flag));
    is_flag.then(|| field[name.len()..].parse().ok())?
}
