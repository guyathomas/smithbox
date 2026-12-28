//! Links below values. Resolve names and text through this project's
//! open banks, including unsaved changes. Map names and part names are
//! display text only: object links carry the stable session ID.
use crate::{
    actions::atlas_entries,
    entities::{references_from, EntityInfo, Role},
    param_links::sfx,
    session::{EntityKind, MapSession, OpenMap},
};
use ed_text::text_core::{find_text, language_name, TextBanks};
use sb_contract::{Decoration, Project, ProjectType, PropertyRow, Result, Target};
use sb_core::{
    props::FieldOfRow,
    reference_helpers::{parse_i32, resolve, Link, Resolved},
};
use sb_maps::meta::FieldMeta;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde_json::json;
use std::{collections::HashMap, sync::Arc};

pub(super) struct Links<'a> {
    project: &'a Project,
    words: Arc<Localization>,
    map: &'a OpenMap,
    id: u32,
    single: bool,
    game: ProjectType,
    references: Option<HashMap<String, u32>>,
}

impl<'a> Links<'a> {
    pub(super) fn of(project: &'a Project, map: &'a OpenMap, target: &Target) -> Result<Self> {
        let id = target.objects[0];
        let maps = project.parts.get::<MapSession>()?;
        let same = target.objects.iter().all(|&id| maps.map_of(id).is_ok_and(|m| m.id() == map.id()));
        let references =
            same.then(|| references_from(map, &[id]).into_iter().map(|r| (r.path.to_string(), r.target)).collect());
        Ok(Self {
            project,
            words: project.shared.get::<Localization>(),
            map,
            id,
            single: target.objects.len() == 1,
            game: project.parts.get::<ProjectModel>()?.descriptor.project_type,
            references,
        })
    }

    pub(super) fn model(&self, row: &mut PropertyRow, of: &FieldOfRow) {
        let Some(name) = of.value.and_then(|v| v.as_str()).filter(|name| !name.is_empty()) else { return };
        let map = self.map.name();
        let command = match self.map.entity(self.id).ok().and_then(|e| e.role()) {
            Some(Role::Enemy | Role::DummyEnemy) => format!("model/load/{name}/Character"),
            Some(Role::Asset | Role::DummyAsset) => format!("model/load/{name}/Asset"),
            Some(Role::MapPiece) => {
                let model = name.replace('m', &format!("{map}_"));
                format!("model/load/{model}/MapPiece/{map}/{name}")
            }
            _ => return,
        };
        row.decorations.push(Decoration::Reference {
            text: self.words.get("MAP_Props_Model").to_owned(),
            tip: Some(self.words.get("MAP_Props_Model_TT").to_owned()),
            command: Some(command),
            new_view: None,
        });
        if !self.single {
            return;
        }
        let atlases = atlas_entries(self.map, &self.map.name_of(self.id));
        for id in &atlases {
            let label = self.words.get("MAP_Props_Atlas");
            let mut text = label.to_owned();
            if atlases.len() > 1 {
                if let Some(file) = self.map.entity(*id).ok().and_then(|entry| entry.parent()) {
                    text.push_str(" · ");
                    text.push_str(&self.map.name_of(file));
                }
                if let Ok(name) = self.map.value(*id, "MaterialName") {
                    if let Some(material) = name.as_str().filter(|name| !name.is_empty()) {
                        text.push_str(" · ");
                        text.push_str(material);
                    }
                }
            }
            self.object(row, *id, Some(&text));
        }
    }

    pub(super) fn texts(&self, row: &mut PropertyRow, of: &FieldOfRow, meta: &FieldMeta) {
        if meta.fmg_refs.is_empty() || self.project.parts.get::<TextBanks>().is_err() {
            return;
        }
        let Some(id) = of.value.and_then(parse_i32) else { return };
        let active = |link: &&sb_maps::meta::Reference| {
            link.condition.as_ref().is_none_or(|(field, expected)| {
                sb_fields::get(of.owner, field).is_ok_and(|other| other.as_integer() == Some(i128::from(*expected)))
            })
        };
        let (yes, no): (Vec<_>, Vec<_>) = meta.fmg_refs.iter().partition(active);
        for link in yes.iter().chain(&no) {
            let current = active(link);
            let name = &link.name;
            row.decorations.push(Decoration::Label {
                text: if current { format!("[{name}]") } else { format!("[!{name}]") },
                active: current,
            });
            if !current {
                continue;
            }
            let Some(found) = find_text(self.project, name, id, link.offset) else {
                row.decorations.push(Decoration::Reference {
                    text: "___".into(),
                    tip: None,
                    command: None,
                    new_view: None,
                });
                continue;
            };
            let language = language_name(found.container.language);
            let command =
                format!("text/select/{language}/{}/{}/{}", found.container.file.name, found.fmg.name, found.id());
            let text = found.text().unwrap_or_else(|| self.words.get("PARAM_FieldDecorator_FmgRef_Null"));
            row.decorations.push(Decoration::reference(text, &command));
            row.decorations
                .push(Decoration::menu(self.words.get("PARAM_FieldDecorator_FmgRef_Go_to_Entry_Action"), command));
        }
    }

    /// MSBReference and MSBRegionIDReference. A region ID points at a
    /// region of the stated type, never an arbitrary matching EntityID.
    pub(super) fn msb(&self, row: &mut PropertyRow, of: &FieldOfRow) {
        let Some(value) = of.value else { return };
        let Some(links) = &self.references else { return };
        let reference = |which: &str| {
            let attr = of.field.attributes.iter().find(|a| a.name == which)?;
            let (_, kind) = attr.args.iter().find(|(k, _)| k == "ReferenceType")?;
            kind.rsplit(['+', '.']).next()
        };
        if let Some(kind) = reference("MSBRegionIDReference") {
            let Some(region) = parse_i32(value) else { return };
            row.decorations.push(Decoration::Label { text: format!("<{kind}>"), active: true });
            let mut matches = self.map.of_kind(EntityKind::Region).filter_map(|(id, entity)| {
                let right_kind = entity.entry()?.kind().name == kind;
                let right_id = self.map.value(id, "RegionID").ok()?.as_integer()? == i128::from(region);
                (right_kind && right_id).then_some(id)
            });
            if let Some(id) = matches.next() {
                self.object(row, id, None);
                if matches.next().is_some() {
                    row.decorations.push(Decoration::Warning {
                        text: self.words.format("MAP_Props_Duplicate_Region", &[&kind, &region]),
                        tip: None,
                    });
                }
            } else {
                row.decorations.push(Decoration::Warning {
                    text: self.words.format("MAP_Props_No_Region", &[&kind, &region]),
                    tip: None,
                });
            }
            return;
        }
        if let Some(kind) = reference("MSBReference") {
            let Some(name) = value.as_str().filter(|name| !name.is_empty()) else { return };
            row.decorations.push(Decoration::Label { text: format!("<{kind}>"), active: true });
            if !links.contains_key(&row.path) {
                row.decorations.push(Decoration::Warning {
                    text: self.words.format("MAP_Props_No_Reference", &[&name]),
                    tip: None,
                });
            }
        }
        if let Some(&id) = links.get(&row.path) {
            self.object(row, id, None);
        }
    }

    fn object(&self, row: &mut PropertyRow, id: u32, label: Option<&str>) {
        let Ok(info) = EntityInfo::new(self.project, self.map, id) else { return };
        row.decorations.push(Decoration::Custom {
            name: "map/object-link".into(),
            data: json!({ "info":info, "label":label, "view":self.map.view() }),
        });
    }

    /// A relative slot first resolves to a param row based on the model.
    /// The effects in that row are links, not replacements for this value.
    pub(super) fn effects(&self, row: &mut PropertyRow, of: &FieldOfRow) {
        if !matches!(
            &*of.field.name,
            "AssetSfxParamRelativeID"
                | "ModelSfxParamRelativeID"
                | "ModelSfxParamRelativeIDs"
                | "AssetSfxParamRelativeIDs"
        ) {
            return;
        }
        let Some(relative) = of.value.and_then(parse_i32) else { return };
        let Ok(model) = self.map.value(self.id, "ModelName") else { return };
        let Some(param) = sfx::table(self.game) else { return };
        let Some(id) = model.as_str().and_then(|name| sfx::row(self.game, name, relative)) else { return };
        let Some(slots) = sfx::effects(self.project, self.game, id) else {
            if self.project.parts.get::<ed_param::bank::ParamBanks>().is_ok() {
                row.decorations.push(Decoration::Warning {
                    text: self.words.format("MAP_Props_Missing_Sfx", &[&param, &id]),
                    tip: None,
                });
            }
            return;
        };
        row.decorations.push(Decoration::reference(format!("{param} {id}"), format!("param/select/-1/{param}/{id}")));
        if slots.is_empty() {
            row.decorations
                .push(Decoration::Hint { text: self.words.get("MAP_Props_No_Effects").to_owned(), tip: None });
        }
        for slot in slots {
            let effect = slot.effect;
            let stem = format!("f{effect:09}");
            let location = if slot.dummy >= 0 {
                self.words.format("MAP_Props_Dummy", &[&slot.dummy])
            } else {
                self.words.get("MAP_Props_Origin").to_owned()
            };
            let tip = Some(self.words.format("MAP_Props_Sfx_Slot", &[&slot.slot, &location]));
            let Some(target) = resolve(self.project, &Link::Effect, i64::from(effect)) else { continue };
            let missing =
                matches!(&target,Resolved::Found(found) if found.is_empty()) || matches!(&target, Resolved::Broken(_));
            if missing {
                row.decorations
                    .push(Decoration::Warning { text: self.words.format("FX_Reference_Missing", &[&stem]), tip });
            } else {
                let mut text = stem;
                if let Resolved::Found(found) = target {
                    if let Some(fx) = found.first().filter(|fx| !fx.text.is_empty()) {
                        text.clone_from(&fx.text);
                    }
                }
                row.decorations.push(Decoration::Reference {
                    text,
                    tip,
                    command: Some(format!("fx/select/{effect}")),
                    new_view: None,
                });
            }
        }
    }
}
