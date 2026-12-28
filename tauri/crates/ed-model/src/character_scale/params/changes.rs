use super::{mul, Param, ParamBanks, Value, TABLES};
use ed_param::edit_core::{FieldEdit, IfTaken, InsertRows, NewNames, ParamField, Place, SetFields, HISTORY};
use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::DetachedRow;
use sb_settings::Localization;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

#[derive(Debug, Default, Clone, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub body: usize,
    /// The first eight NpcParam rows named in the in-place edit summary.
    pub body_ids: Vec<i32>,
    pub attacks: usize,
    pub attack_forks: usize,
    pub variation_forks: usize,
    /// A shared variation can have several BehaviorParam rows.
    pub behavior_copies: usize,
    pub cameras: usize,
    pub camera_forks: usize,
    pub spacing: usize,
    pub npc_copies: usize,
    pub think_copies: usize,
    pub notes: Vec<String>,
}

#[derive(Default)]
pub struct Row {
    pub new: Option<i32>,
    pub fields: BTreeMap<String, Value>,
}

#[derive(Default)]
pub struct Plan {
    pub rows: BTreeMap<(&'static str, usize), Row>,
    pub stats: Stats,
}

#[derive(PartialEq, Eq, Serialize)]
pub struct Revision(Vec<(&'static str, DocId, u64)>);
impl Revision {
    pub fn of(p: &Project) -> Self {
        let banks = p.parts.get::<ParamBanks>().ok();
        Self(
            TABLES
                .into_iter()
                .filter_map(|name| {
                    let doc = banks?.primary.get(name)?;
                    Some((name, doc.id, doc.changes()))
                })
                .collect(),
        )
    }
    pub fn check(&self, p: &Project) -> Result<()> {
        if *self == Self::of(p) {
            Ok(())
        } else {
            Err(AppError::conflict("The character's params changed. Review the scale again before applying it."))
        }
    }
}
impl Plan {
    pub(super) fn fork(&mut self, param: &'static str, index: usize, id: i32) {
        self.rows.entry((param, index)).or_default().new = Some(id);
    }
    pub(super) fn change(&mut self, param: &'static str, index: usize, name: &str, value: Value) {
        self.rows.entry((param, index)).or_default().fields.insert(name.to_owned(), value);
    }
    pub(super) fn scale<'b>(
        &mut self,
        name: &'static str,
        param: &Param,
        index: usize,
        fields: impl IntoIterator<Item = &'b str>,
        scale: f32,
    ) -> bool {
        let mut any = false;
        for key in fields {
            let Some(col) = param.column(key) else { continue };
            let Ok(Value::F32(v)) = param.value(index, col) else { continue };
            if v == 0. || (key.starts_with("squat") && v == -1.) {
                continue;
            }
            let scaled = mul(v, scale);
            if scaled != v {
                self.change(name, index, key, Value::F32(scaled));
                any = true;
            }
        }
        any
    }

    /// A failed publication must take all param edits back, including any
    /// references to new IDs. Grouping through Edit handles the rollback.
    pub fn apply<R>(
        self,
        p: &mut Project,
        character: &str,
        publish: impl FnOnce(&mut Project) -> Result<R>,
    ) -> Result<R> {
        if self.rows.is_empty() {
            return publish(p);
        }
        let words = p.shared.get::<Localization>();
        let banks = p.parts.get::<ParamBanks>()?;
        let mut copies = BTreeMap::<DocId, Vec<DetachedRow>>::new();
        let mut seen = BTreeSet::new();
        let mut edits = vec![];
        for ((name, i), row) in self.rows {
            let gone = || AppError::conflict(format!("A row of {name} has changed."));
            let doc = banks.primary.get(name).ok_or_else(gone)?;
            let param = doc.param();
            if !p.documents().is_open(doc.id) || i >= param.rows().len() {
                return Err(gone());
            }
            let mut copy = if let Some(id) = row.new {
                if !seen.insert((name, id)) || param.contains_row(id) {
                    return Err(AppError::conflict(format!("{name} {id} is no longer free.")));
                }
                let mut copy = param.copy_row(i)?;
                let label =
                    copy.name.as_deref().filter(|s| !s.is_empty()).map_or_else(|| copy.id.to_string(), str::to_string);
                copy.name = Some(words.format("CHRSCALE_Row_Name", &[&label, &character]));
                copy.id = id;
                Some(copy)
            } else {
                None
            };
            for (key, value) in row.fields {
                let col = param.column(&key).ok_or_else(gone)?;
                let value = value.convert(col.display_type(), col.is_bit_field())?;
                if let Some(copy) = &mut copy {
                    col.write(&mut copy.data, param.big_endian, &value)?;
                    if col.read(&copy.data, param.big_endian)? != value {
                        return Err(AppError::invalid(format!("{name}.{key} cannot hold the new value.")));
                    }
                } else {
                    edits.push(FieldEdit { row: doc.row_uid(i), field: ParamField::Column(*col), value });
                }
            }
            if let Some(copy) = copy {
                copies.entry(doc.id).or_default().push(copy);
            }
        }
        let edits = SetFields::new(p, edits)?;
        let description = Description::new(format!("Scale {character}"));
        p.group(HISTORY, description, move |p| {
            for (id, rows) in copies {
                let add = InsertRows::new(id, rows, Place::ById(IfTaken::Next(1)), NewNames::Keep);
                p.execute(HISTORY, Box::new(add))?;
            }
            if let Some(edits) = edits {
                p.execute(HISTORY, Box::new(edits))?;
            }
            publish(p)
        })
        .map(|(result, _)| result)
    }
}
