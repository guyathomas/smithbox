//! What the arguments of commands and functions refer to. It follows from the role in the catalogue and the name of the
//! argument, in the same way for both.

use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;

use super::catalog::{ArgDef, CallDef};
use super::expr::{Expr, SEPARATOR, STOP_IF_FALSE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    EventFlag,
    /// A row of the first of these params that the project has.
    Param(&'static [&'static str]),
    /// A row of the param for the type of item (see [`item_param`]) that another argument of the call has.
    Item {
        /// The index of that argument.
        selector: usize,
    },
    /// An entry of the FMG that the Text Editor calls this. The name is in those of its DLC FMGs too.
    Text(&'static str),
    /// An entity of the map that the script belongs to.
    Entity,
    /// A machine of the same file.
    Machine,
}

/// The FMG with the text of the talk menus.
fn talk_text_fmg(game: ProjectType) -> &'static str {
    match game {
        ProjectType::ER | ProjectType::NR => "Event_Text_for_Talk",
        ProjectType::DB_NT => "Event_Text_For_Talk",
        _ => "Event_Text",
    }
}

/// The param that a value of an item type's enum means.
pub fn item_param(type_name: &str) -> Option<&'static str> {
    match &*to_lower_invariant(type_name) {
        "weapon" => Some("EquipParamWeapon"),
        "protector" | "armor" => Some("EquipParamProtector"),
        "accessory" | "ring" | "talisman" => Some("EquipParamAccessory"),
        "goods" | "item" => Some("EquipParamGoods"),
        "gem" | "ashofwar" => Some("EquipParamGem"),
        _ => None,
    }
}

impl CallDef {
    /// The role of an argument.
    pub fn role(&self, index: usize, game: ProjectType) -> Option<Role> {
        let arg = self.args.get(index)?;
        let lower = |arg: &ArgDef| to_lower_invariant(arg.name.as_deref().unwrap_or_default());
        let name = lower(arg).replace('_', "");
        let name = &*name;
        let is = |role: &str| arg.role.as_deref() == Some(role);

        // The end of a range of rows (shops), which need not be a row
        if name.starts_with("end") && name.contains("param") {
            return None;
        }
        // Names that say which param come first
        if is("Talk") || name == "talkparamrow" || name == "talkid" && game != ProjectType::DS1R {
            return Some(Role::Param(&["TalkParam"]));
        }
        if is("Shop") || name.contains("shoplineupparam") || name.contains("shopid") {
            return Some(Role::Param(&["ShopLineupParam", "ShopLineupParam_Recipe"]));
        }
        if is("Lot") || name.contains("itemlotparam") || name == "itemlotid" {
            return Some(Role::Param(&["ItemLotParam_map", "ItemLotParam", "ItemLotParam_enemy"]));
        }
        if is("ActionButton") || name.contains("actionbuttonparam") {
            return Some(Role::Param(&["ActionButtonParam"]));
        }
        if name.contains("speffect") {
            return Some(Role::Param(&["SpEffectParam"]));
        }
        if is("Goods") || name == "goodsid" {
            return Some(Role::Param(&["EquipParamGoods"]));
        }
        if is("Gesture") || name == "gestureid" {
            return Some(Role::Param(&["GestureParam", "EquipParamGesture"]));
        }
        if name == "bonfirewarpid" || name.contains("bonfirewarpparam") {
            return Some(Role::Param(&["BonfireWarpParam"]));
        }
        if is("Item") || matches!(name, "itemid" | "newitemid" | "itemidtoreplace") {
            let is_type = |arg: &ArgDef| {
                arg.role.as_deref() == Some("ItemType") || matches!(&*lower(arg), "itemcategory" | "itemtype")
            };
            let selector = self.args.iter().position(is_type).filter(|selector| *selector != index);
            return Some(selector.map_or(Role::Param(&["EquipParamGoods"]), |selector| Role::Item { selector }));
        }
        let is_flag = name.ends_with("flag") || name.ends_with("flagid");
        if is("EventFlag") || is_flag && !["state", "status", "bits"].iter().any(|word| name.contains(word)) {
            return Some(Role::EventFlag);
        }
        // The text effects of Armored Core 6 use another FMG
        let is_effect = self.name.as_deref().is_some_and(|name| name.contains("TextEffect"));
        if (name.ends_with("textid") || name == "msgid") && !is_effect {
            return Some(Role::Text(talk_text_fmg(game)));
        }
        if name.ends_with("entityid") {
            return Some(Role::Entity);
        }
        (is("Machine") || name == "machineid").then_some(Role::Machine)
    }
}

/// The call that the value at a path is an argument of, and which argument. Marks around the value don't count.
pub fn call_around<'a>(root: &'a Expr, path: &[usize]) -> Option<(&'a Expr, usize)> {
    let mut node = root;
    let mut around = None;
    for index in path {
        around = match node {
            Expr::Unary { op: SEPARATOR | STOP_IF_FALSE, .. } => around,
            Expr::Call(_) => index.checked_sub(1).map(|arg| (node, arg)),
            _ => None,
        };
        node = node.children().get(*index)?;
    }
    around
}
