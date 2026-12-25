//! The params that are named by a rule of their own (`RowNameGeneratorRules.cs`), because the general sources give them poor
//! names.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use sb_project::project_model::AliasType;

use super::generator::{characters_of_id, Generator, Named, RowAt, Source};
use super::links::{column, Link};
use super::text::{clean, cut, first_digits, scaling_field, short_label};

const BETWEEN: &str = ", ";

const PLAYER_BEHAVIORS: &[&str] = &["BehaviorParam_PC"];
const NPC_BEHAVIORS: &[&str] = &["BehaviorParam"];
const BEHAVIORS: &[&str] = &["BehaviorParam", "BehaviorParam_PC"];
const BULLETS: &[&str] = &["Bullet"];

impl<'a> Generator<'a> {
    /// What the rule of a param says. `None` when the param has no rule; a rule can also find no name.
    pub(super) fn by_rule(&self, row: RowAt) -> Option<Option<Named>> {
        let name = &*self.docs[row.0].name;
        let id = self.id(row);
        Some(match name {
            // Attacks: the behaviors that use them, else the bullets. The behaviors know whether they are for the player or
            // not, because both kinds refer to both params
            "AtkParam_Pc" => self.by_incoming(row, Some(&[PLAYER_BEHAVIORS, BULLETS])),
            "AtkParam_Npc" => self.by_incoming(row, Some(&[NPC_BEHAVIORS, BULLETS])),
            // The bullets that make a bullet come after the behaviors that fire it
            "AtkParam" | "Bullet" => self.by_incoming(row, Some(&[BEHAVIORS, BULLETS])),
            "BehaviorParam" | "BehaviorParam_PC" if self.options.animations => self.by_animation(row),
            "BehaviorParam" | "BehaviorParam_PC" => None,
            "AttackElementCorrectParam" => self.by_scaling(row),
            "EquipMtrlSetParam" => self.by_items(row, "materialId", "itemNum"),
            "GameAreaParam" => self.by_flag(row, "defeatBossFlagId"),
            "Magic" => self.by_same_id(row, "EquipParamGoods"),
            "NpcParam" => self.by_field(row, "nameId").or_else(|| self.by_character_id(row)),
            "NpcThinkParam" => self.by_same_id(row, "NpcParam").or_else(|| self.by_character_id(row)),
            "ResistCorrectParam" => self.by_uses(row, "NpcParam"),
            "ShopLineupParam" => self.by_field(row, "equipId"),
            "SwordArtsParam" => self.by_field(row, "textId"),
            "CharaInitParam" => self.by_incoming(row, Some(&[&["BaseChrSelectMenuParam"]])),
            "AssetEnvironmentGeometryParam" => self.by_asset_id(id),
            // The map that the ID of the row begins with
            "BuddyStoneParam"
            | "CutsceneGparamTimeParam"
            | "CutsceneGparamWeatherParam"
            | "CutsceneMapIdParam"
            | "CutSceneTextureLoadParam"
            | "MapDefaultInfoParam"
            | "MapGdRegionInfoParam"
            | "PlayRegionParam"
            | "RollingObjLotParam" => self.by_map(id.into(), ""),
            "MapGridCreateHeightDetailLimitInfo" => self.by_map_field(row, "currentGridBlockId"),
            "ChrModelParam" => {
                let found = self.character_alias(first_digits(id.into(), 4));
                found.map(|(name, character)| self.by_character(name, &character))
            }
            "MapNameTexParam" => self.by_text_of_any_sign(row, "mapNameId"),
            "RideParam" => self.by_characters(row, "atkChrId", "defChrId"),
            "ThrowParam" => self.by_characters(row, "AtkChrId", "DefChrId"),
            // Elden Ring has two of them
            name if name.starts_with("ItemLotParam") => self.by_item_lot(row),
            _ => return None,
        })
    }

    fn ruled(&self, name: String, label: &str, detail: String) -> Option<Named> {
        Some(self.named(name, label, Source::ParamRule, detail))
    }

    fn link(&self, param: usize, field: &str) -> Option<&Link<'a>> {
        self.links(param).iter().find(|link| link.field == field)
    }

    fn by_field(&self, row: RowAt, field: &str) -> Option<Named> {
        let link = self.link(row.0, field)?;
        let (name, detail) = self.target_of(link, row)?;
        self.ruled(name, link.label, detail)
    }

    /// A field with an event flag, also when it isn't known as one.
    fn by_flag(&self, row: RowAt, field: &str) -> Option<Named> {
        let param = self.docs[row.0].param();
        let link = match self.link(row.0, field) {
            Some(link) => Link { alias: link.alias.or(Some((AliasType::EventFlags, None))), ..link.clone() },
            None => {
                let column = column(param, field)?;
                Link {
                    column,
                    field: &param.field(&column)?.internal_name,
                    label: self.labels.of(param, &column),
                    rows: Vec::new(),
                    texts: Vec::new(),
                    alias: Some((AliasType::EventFlags, None)),
                }
            }
        };
        let (name, detail) = self.target_of(&link, row)?;
        self.ruled(name, link.label, detail)
    }

    /// A negative ID shows the text of the positive one.
    fn by_text_of_any_sign(&self, row: RowAt, field: &str) -> Option<Named> {
        let link = self.link(row.0, field)?;
        let value = self.number(row, &link.column)?.checked_abs().filter(|value| *value > 0)?;
        let (name, detail) = self.text_with(link, row, value)?;
        self.ruled(name, link.label, detail)
    }

    fn by_same_id(&self, row: RowAt, other: &str) -> Option<Named> {
        let param = self.param(other)?;
        let id = self.id(row);
        let same = self.docs[param].rows_with_id(id).next()?;
        let name = self.any_name_of((param, same))?;
        self.ruled(name, other, self.say("PARAM_RowNameGen_Detail_Same_Id", &[&other, &id]))
    }

    fn by_character(&self, name: String, character: &str) -> Named {
        self.named(name, "", Source::ParamRule, self.say("PARAM_RowNameGen_Detail_Character_Id", &[&character]))
    }

    /// The character that the ID of the row belongs to, by its alias or else its name.
    fn by_character_id(&self, row: RowAt) -> Option<Named> {
        let is_there = |name: &String| {
            let number = name.trim_start_matches('c').trim_start_matches('0');
            self.alias(AliasType::Characters, number).is_some() || self.has_time_act(name)
        };
        let character = characters_of_id(self.id(row)).find(is_there)?;
        Some(self.by_character(self.character_name(&character), &character))
    }

    /// The alias of a character, or of the one that it is a variant of, with its name.
    fn character_alias(&self, number: i64) -> Option<(String, String)> {
        let number = if number > 9999 { first_digits(number, 4) } else { number };
        [number, number / 10 * 10, number / 100 * 100].into_iter().find_map(|number| {
            let name = self.alias(AliasType::Characters, &number.to_string()).and_then(clean)?;
            Some((name, format!("c{number:04}")))
        })
    }

    /// `Player - Torrent`: 0 is the player, and -1 is no character.
    fn by_characters(&self, row: RowAt, first: &str, second: &str) -> Option<Named> {
        let param = self.docs[row.0].param();
        let columns = [column(param, first)?, column(param, second)?];
        let characters = columns.map(|column| {
            let number = self.number(row, &column).filter(|number| *number >= 0)?;
            self.character_alias(number.into())
        });
        if characters.iter().all(Option::is_none) {
            return None;
        }
        let [(first, first_id), (second, second_id)] =
            characters.map(|character| character.unwrap_or_else(|| ("?".to_owned(), "?".to_owned())));
        let detail = self.say("PARAM_RowNameGen_Detail_Character_Pair", &[&first_id, &second_id]);
        self.ruled(format!("{first} - {second}"), "", detail)
    }

    fn by_asset_id(&self, id: i32) -> Option<Named> {
        let asset = Some(id).filter(|id| *id >= 0).map(|id| format!("aeg{:03}_{:03}", id / 1000, id % 1000))?;
        let name = clean(self.alias(AliasType::Assets, &asset)?)?;
        self.ruled(name, "", self.say("PARAM_RowNameGen_Detail_Asset_Id", &[&asset]))
    }

    fn by_map(&self, number: i64, label: &str) -> Option<Named> {
        let (name, map) = self.map_name(number)?;
        self.ruled(name.to_owned(), label, self.say("PARAM_RowNameGen_Detail_Map_Id", &[&map]))
    }

    fn by_map_field(&self, row: RowAt, field: &str) -> Option<Named> {
        let param = self.docs[row.0].param();
        let column = column(param, field)?;
        let value = self.number(row, &column).filter(|value| *value > 0)?;
        self.by_map(value.into(), self.labels.of(param, &column))
    }

    /// The name of the map that a number begins with, and its ID: 8 digits are a map, and 4 are an area.
    fn map_name(&self, number: i64) -> Option<(&str, String)> {
        let digits = Some(number).filter(|number| *number >= 1000)?.to_string();
        let names = self.map_names.get_or_init(|| {
            let mut names = HashMap::new();
            let entries = self.model.aliases.list(AliasType::MapNames);
            // The first map of an area is the one that names it
            let (first, others): (Vec<_>, Vec<_>) = entries.iter().partition(|entry| entry.id.ends_with("_00_00"));
            for entry in first.into_iter().chain(others) {
                let (Some(area), Some(name)) = (entry.id.get(..6), clean(&entry.name)) else { continue };
                names.entry(entry.id.to_ascii_lowercase()).or_insert_with(|| name.clone());
                names.entry(area.to_ascii_lowercase()).or_insert(name);
            }
            names
        });
        let map = digits.get(..8).map(|d| format!("m{}_{}_{}_{}", &d[..2], &d[2..4], &d[4..6], &d[6..]));
        let area = format!("m{}_{}", &digits[..2], &digits[2..4]);
        map.into_iter().chain([area]).find_map(|id| Some((names.get(&id)?.as_str(), id)))
    }

    fn by_item_lot(&self, row: RowAt) -> Option<Named> {
        let named = self.by_items(row, "lotItemId", "lotItemNum")?;
        let id = i64::from(self.id(row));
        let map = self.map_name(id).filter(|_| self.options.item_lot_map && id >= 10_000_000);
        Some(match map {
            Some((map, _)) => Named { name: cut(format!("{map} - {}", named.name)), ..named },
            None => named,
        })
    }

    /// `Golden Rune [1] x3, Dagger`: what the numbered fields hold, with how many of each.
    fn by_items(&self, row: RowAt, field: &str, count: &str) -> Option<Named> {
        let param = self.docs[row.0].param();
        let items = self.links(row.0).iter().filter_map(|link| {
            let number = link.field.strip_prefix(field)?;
            if number.is_empty() || !number.bytes().all(|digit| digit.is_ascii_digit()) {
                return None;
            }
            let (name, _) = self.target_of(link, row)?;
            let count = column(param, &format!("{count}{number}")).and_then(|column| self.number(row, &column));
            Some(match count {
                Some(count @ 2..) => format!("{name} x{count}"),
                _ => name,
            })
        });
        let items: Vec<_> = items.collect();
        if items.is_empty() {
            return None;
        }
        self.ruled(items.join(BETWEEN), "", self.say("PARAM_RowNameGen_Detail_Item_List", &[&items.len()]))
    }

    /// `Physical: STR DEX, Magic: INT`: the scaling that is on.
    fn by_scaling(&self, row: RowAt) -> Option<Named> {
        let param = self.docs[row.0].param();
        let mut has_fields = false;
        let mut stats: IndexMap<&str, Vec<&str>> = IndexMap::new();
        for column in param.columns() {
            let Some((kind, stat)) = param.field(column).and_then(|field| scaling_field(&field.internal_name)) else {
                continue;
            };
            has_fields = true;
            if self.number(row, column).is_none_or(|value| value == 0) {
                continue;
            }
            // `Physical Scaling: ARC` says it in the words of the user
            let label = self.labels.of(param, column);
            let (kind, stat) = match label.rsplit_once(':').filter(|(kind, stat)| !kind.is_empty() && !stat.is_empty())
            {
                Some((kind, stat)) => (without_scaling(kind.trim()), stat.trim()),
                None => (kind, stat),
            };
            stats.entry(kind).or_default().push(stat);
        }
        if !has_fields {
            return None;
        }
        let name = match stats.is_empty() {
            true => self.words.get("PARAM_RowNameGen_Name_No_Scaling").to_owned(),
            false => {
                let kinds = stats.iter().map(|(kind, stats)| format!("{kind}: {}", stats.join(" ")));
                kinds.collect::<Vec<_>>().join(BETWEEN)
            }
        };
        self.ruled(name, "", self.words.get("PARAM_RowNameGen_Detail_Scaling").to_owned())
    }

    /// The fields of a param that lead to the row, those that do so most first.
    fn by_uses(&self, row: RowAt, by: &str) -> Option<Named> {
        let all = self.incoming.get(&row)?;
        let mut counts: IndexMap<&str, usize> = IndexMap::new();
        for from in all.iter().filter(|from| self.docs[from.row.0].name == by) {
            *counts.entry(from.label).or_default() += 1;
        }
        counts.sort_by(|_, a, _, b| b.cmp(a));
        let labels: IndexSet<_> = counts.keys().map(|label| short_label(label)).collect();
        if labels.is_empty() {
            return None;
        }
        let name = labels.into_iter().collect::<Vec<_>>().join(BETWEEN);
        self.ruled(name, "", self.say("PARAM_RowNameGen_Detail_Field_Usage", &[&by, &all.len()]))
    }
}

fn without_scaling(kind: &str) -> &str {
    const END: &str = " Scaling";
    let at = kind.len().saturating_sub(END.len());
    match kind.get(at..) {
        Some(end) if end.eq_ignore_ascii_case(END) => &kind[..at],
        _ => kind,
    }
}
