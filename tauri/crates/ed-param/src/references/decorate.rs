//! What the fields of a row refer to, beside their values (`ParamFieldDecorators.cs`).

use std::collections::HashMap;

use sb_contract::{Decoration, Decorator, Project, PropertyRow, Result, Target};
use sb_core::reference_helpers::{self, Link, ParamLink};
use sb_params::Value;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{Localization, ParamEditorSettings, Settings};
use serde_json::json;

use super::resolve::{as_id, holds, FoundRow, Rows};
use super::{color, field_offset, files, icons, search, texts};
use crate::assets::{Alias, FieldMeta, ParamMeta};
use crate::bank::ParamBanks;
use crate::edit_core::ParamField;
use crate::search_engine::RowRef;
use crate::ui_fields::{comparable, fields::paths};

/// For the rows of params. The stay params of Dark Souls III show no references in C# either.
pub struct References;

impl Decorator for References {
    /// Of the first object, whose values the grid shows.
    fn decorate(&self, project: &Project, target: &Target, lines: &mut [PropertyRow]) -> Result<()> {
        let banks = project.parts.get::<ParamBanks>()?;
        let found = target.objects.first().and_then(|row| banks.find(*row));
        let Some(row) = found.and_then(|(doc, index)| RowRef::new(doc, index)) else { return Ok(()) };
        let Some(def) = row.doc.param().applied_paramdef() else { return Ok(()) };
        let settings = project.shared.get::<Settings>();
        let words = project.shared.get::<Localization>();
        let rows = Rows { banks, assets: project.parts.get()?, words: &words };
        let Some(meta) = rows.meta(row.doc) else { return Ok(()) };
        let columns = row.doc.param().columns();
        let paths = paths(def, columns);
        let places: HashMap<_, _> = paths.iter().map(String::as_str).zip(columns).collect();
        for line in lines {
            let Some(column) = places.get(line.path.as_str()) else { continue };
            let Some(field) = meta.fields.get(column.field_index()) else { continue };
            let Ok(value) = row.value(&ParamField::Column(**column)) else { continue };
            let Some(name) = column.field(def).map(|field| field.internal_name.as_str()) else { continue };
            let settings = &settings.param_editor;
            let of = Field { project, settings, words: &words, rows, row, meta, field, name, value };
            of.decorate(line);
        }
        Ok(())
    }
}

/// One field of the row that is shown.
pub(super) struct Field<'a> {
    pub project: &'a Project,
    pub settings: &'a ParamEditorSettings,
    pub words: &'a Localization,
    pub rows: Rows<'a>,
    pub row: RowRef<'a>,
    pub meta: &'a ParamMeta,
    pub field: &'a FieldMeta,
    /// Its internal name.
    pub name: &'a str,
    pub value: Value,
}

impl Field<'_> {
    fn decorate(&self, line: &mut PropertyRow) {
        if self.is_reference() {
            line.decorations.push(Decoration::IsReference);
        }
        self.params(line);
        self.group(line);
        line.decorations.extend(texts::decorations(self));
        self.aliases(line);
        self.tile(line);
        line.decorations.extend(icons::decorations(self));
        line.decorations.extend(field_offset::decorations(self));
        line.decorations.extend(color::picker(self));
        if self.settings.ParamEditor_Field_Context_Display_Reference_Search {
            line.decorations.extend(search::entries(self));
            line.decorations.extend(files::entries(self));
        }
    }

    /// `HasAnyReferenceElements`: by the metadata, whatever the value finds and the settings show.
    fn is_reference(&self) -> bool {
        let field = self.field;
        !field.refs.is_empty()
            || !field.fmg_refs.is_empty()
            || !field.map_fmg_refs.is_empty()
            || !field.ext_refs.is_empty()
            || field.virtual_ref.is_some()
            || field.ref_group.is_some()
            || field.icon_config.is_some()
    }

    pub fn text(&self, key: &str) -> String {
        self.words.get(key).to_owned()
    }

    /// `ParamReferenceHelper`
    fn params(&self, line: &mut PropertyRow) {
        if self.field.refs.is_empty() {
            return;
        }
        let link = |link: &crate::assets::ParamRef| ParamLink {
            param: link.param.clone(),
            offset: link.offset,
            active: holds(&self.row, link.condition.as_ref()),
        };
        let params: Vec<_> = self.field.refs.iter().map(link).collect();
        let id = as_id(&self.value);
        let found = id.into_iter().flat_map(|id| {
            let active = params.iter().filter(|link| link.active);
            active.filter_map(move |link| self.rows.find(&link.param, link.offset, id))
        });
        let names: Vec<_> = found.flat_map(|found| self.copy_name(&found)).collect();
        self.add(line, &Link::Param { params }, self.settings.ParamEditor_Field_List_Display_References);
        line.decorations.extend(names);
    }

    /// The menu entries for the names of the row and the one it refers to: each can take that of the other. C# offers to
    /// replace a name only with Ctrl.
    fn copy_name(&self, found: &FoundRow) -> Vec<Decoration> {
        let is_named = |name: &&str| !name.trim().is_empty();
        let (own, other) = (self.row.name.filter(is_named), found.row.name.filter(is_named));
        let Some(uid) = self.row.uid().filter(|_| own != other) else { return Vec::new() };
        let action = |label, from: u32, to: u32| Decoration::Action {
            label,
            tip: None,
            command: "param/references/copy-name".to_owned(),
            args: json!({ "from": from, "to": to }),
        };
        let take = other.map(|name| {
            let label = self.words.format("PARAM_FieldDecorator_ParamRef_Inherit_Ref_Row_Name_Action", &[&name]);
            action(label, found.uid(), uid)
        });
        let give = own.map(|_| {
            let key = "PARAM_FieldDecorator_ParamRef_Proliferate_Name_to_Ref_Action";
            action(self.words.format(key, &[&found.param()]), uid, found.uid())
        });
        take.into_iter().chain(give).collect()
    }

    /// `GroupReferenceHelper`: the params of Dark Souls II that are split over the maps. Only those that have the row are
    /// named.
    fn group(&self, line: &mut PropertyRow) {
        let group = self.field.ref_group.as_ref().and_then(|name| self.rows.assets.field_reference_groups.get(name));
        let (Some(group), Some(id)) = (group, as_id(&self.value)) else { return };
        let is_shown = self.settings.ParamEditor_Field_List_Display_References;
        let has_names = self.settings.ParamEditor_Field_List_GroupReference_DisplayCommunityName;
        for (name, found) in self.rows.in_group(group, id) {
            if is_shown {
                let name = if has_names { name } else { found.param() };
                line.decorations.push(Decoration::Label { text: format!("<{name}>"), active: true });
            }
            // What an offset leads to is named, but C# doesn't go there
            if found.row.id != id {
                continue;
            }
            if is_shown {
                line.decorations.push(Decoration::Reference {
                    text: found.text.clone(),
                    tip: None,
                    command: Some(found.command()),
                    new_view: Some(found.new_view()),
                });
            }
            let label = |key| self.words.format(key, &[&found.text]);
            let go = Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_Action"), found.command());
            let open = Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_New_View_Action"), found.new_view());
            line.decorations.extend([go, open]);
            line.decorations.extend(self.copy_name(&found));
        }
    }

    fn aliases(&self, line: &mut PropertyRow) {
        let is_shown = self.settings.ParamEditor_Field_List_Display_Enums;
        if self.field.particle_alias {
            self.add(line, &Link::Effect, is_shown);
        }
        if self.field.sound_alias {
            self.add(line, &Link::Sound { letter: None }, is_shown);
        }
        let mut list = |aliases, is_shown| self.add(line, &Link::Alias { aliases }, is_shown);
        if let Some(alias) = &self.field.flag_alias {
            list(AliasType::EventFlags, is_shown && self.is_active(alias));
        }
        if self.field.cutscene_alias {
            list(AliasType::Cutscenes, is_shown);
        }
        if let Some(alias) = &self.field.movie_alias {
            list(AliasType::Movies, is_shown && self.is_active(alias));
        }
        if self.field.character_alias {
            list(AliasType::Characters, is_shown);
        }
    }

    /// `ConditionalAliasEnumHelper.IsActive`
    fn is_active(&self, alias: &Alias) -> bool {
        let Some(condition) = alias.condition.as_ref().filter(|condition| !condition.field.is_empty()) else {
            return true;
        };
        let field = ParamField::of(self.row.doc.param(), &condition.field);
        let value = field.and_then(|field| self.row.value(&field).ok()).and_then(|value| value.to_i32().ok());
        let wanted: Option<i32> = condition.value.trim().parse().ok();
        value.is_none() || wanted.is_none() || value == wanted
    }

    /// What a value leads to. The menu is there also when the settings hide the rest.
    fn add(&self, line: &mut PropertyRow, link: &Link, is_shown: bool) {
        let mut found = reference_helpers::decorations(self.project, link, &comparable(&self.value));
        if !is_shown {
            found.retain(|one| {
                matches!(one, Decoration::Menu { .. } | Decoration::Pick { .. } | Decoration::Search { .. })
            });
        }
        line.decorations.extend(found);
    }

    /// `TileReferenceHelper`: a map by the first four digits of its name.
    fn tile(&self, line: &mut PropertyRow) {
        if self.field.tile_ref.is_none() || !self.settings.ParamEditor_Field_List_Display_Enums {
            return;
        }
        let text = self.text("PARAM_FieldDecorator_TileRef_Label").trim().to_owned();
        line.decorations.push(Decoration::Label { text, active: true });
        let Ok(model) = self.project.parts.get::<ProjectModel>() else { return };
        let value = self.value.to_string();
        let is_it = |id: &str| {
            let digits: String = id.chars().filter(|c| !matches!(c, 'm' | '_')).take(4).collect();
            id.len() > 5 && digits == value
        };
        let maps = model.aliases.list(AliasType::MapNames);
        if let Some(map) = maps.iter().rev().find(|map| is_it(&map.id)) {
            line.decorations.push(Decoration::hint(&map.name));
        }
    }
}
