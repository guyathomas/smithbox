//! Act Outline: what a script defines, and the SpEffects and animations that it uses (`LuaOutline.cs`).

use ed_param::bank::ParamBanks;
use sb_contract::{Project, Registry, Result};
use sb_lua::lua_lang::{LuaReference, LuaReferences};
use serde::Serialize;
use ts_rs::TS;

use super::library::OfScript;
use super::LuaBank;

pub(super) fn register(r: &mut Registry) {
    r.query("lua/outline", |project, args: OfScript| outline(project, args.script));
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LuaOutline")]
pub struct Outline {
    /// Without a syntax error. Otherwise the rest is empty.
    pub is_valid: bool,
    pub definitions: Vec<OutlineDefinition>,
    pub sp_effects: Vec<OutlineReference>,
    pub animations: Vec<OutlineReference>,
    /// The character that the goal of the script is for: `c4300`.
    pub character: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LuaOutlineDefinition")]
pub struct OutlineDefinition {
    pub name: String,
    /// From 1.
    pub line: usize,
    pub is_function: bool,
    pub is_top_level: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaOutlineReference")]
pub struct OutlineReference {
    /// As text because it has 64 bits.
    pub id: String,
    /// Of the row of SpEffectParam, or `a000_003004` of an animation.
    pub name: String,
    pub uses: Vec<OutlineUse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaOutlineUse")]
pub struct OutlineUse {
    pub line: usize,
    pub call: String,
}

fn references(found: Vec<LuaReference>, name: impl Fn(i64) -> String) -> Vec<OutlineReference> {
    let of = |found: LuaReference| OutlineReference {
        id: found.id.to_string(),
        name: name(found.id),
        uses: found.uses.into_iter().map(|of| OutlineUse { line: of.line, call: of.call }).collect(),
    };
    found.into_iter().map(of).collect()
}

/// Null as long as the script isn't text, or when it is gone.
fn outline(project: &Project, script: u32) -> Result<Option<Outline>> {
    let bank = project.parts.get::<LuaBank>()?;
    let Ok(script) = bank.script(script) else { return Ok(None) };
    let Some(parse) = script.text().map(|text| text.parse()) else { return Ok(None) };
    if !parse.is_valid() {
        return Ok(Some(Outline { character: script.character.clone(), ..Outline::default() }));
    }
    let definitions = parse.definitions.iter().filter_map(|definition| {
        Some(OutlineDefinition {
            name: definition.name.clone()?,
            line: definition.line,
            is_function: definition.is_function,
            is_top_level: definition.is_top_level,
        })
    });
    let LuaReferences { sp_effects, animations } = LuaReferences::read(parse);
    let param = project.parts.get::<ParamBanks>().ok().and_then(|banks| banks.primary.get("SpEffectParam"));
    let sp_effect = |id: i64| {
        let rows = param.map(|param| param.param().rows()).unwrap_or_default();
        rows.iter().find(|row| i64::from(row.id) == id).and_then(|row| row.name.clone()).unwrap_or_default()
    };
    Ok(Some(Outline {
        is_valid: true,
        definitions: definitions.collect(),
        sp_effects: references(sp_effects, sp_effect),
        animations: references(animations, |id| format!("a{:03}_{:06}", id / 1_000_000, id % 1_000_000)),
        character: script.character.clone(),
    }))
}
