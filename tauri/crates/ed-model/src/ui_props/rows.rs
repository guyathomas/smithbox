use std::cell::RefCell;
use std::collections::HashSet;

use sb_contract::props::{Choice, Options};
use sb_contract::{Decoration, Project, PropertyRow, Result, Target, Widget};
use sb_core::props::{rows_of, short_name, FieldOfRow, RowOptions};
use sb_core::reference_helpers::convert_to_i64;
use sb_edit::Edit;
use sb_fields::{FieldDesc, FieldType, Object};
use sb_settings::settings::ModelEditorSettings;
use sb_settings::{Localization, Settings};
use serde_json::json;

use super::references::References;
use crate::edge::FrameEntry;
use crate::model_core::{ModelDoc, ModelMeta, ModelViews, ObjectKind};
use sb_core::props::PropertySearch as Search;

/// What the rows get beside their values.
struct Decorator<'a> {
    settings: &'a ModelEditorSettings,
    meta: &'a ModelMeta,
    /// The folder of the names: that of the file the object is of.
    kind: &'static str,
    references: References<'a>,
    search: Option<Search>,
    /// The paths of the rows that the search finds.
    found: RefCell<HashSet<String>>,
}

pub(super) fn rows(
    project: &Project,
    doc: &ModelDoc,
    target: &Target,
    objects: &[&dyn Object],
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    let words = project.shared.get::<Localization>();
    let settings = project.shared.get::<Settings>();
    let settings = &settings.model_editor;
    let first = target.objects[0];
    // The view can have been closed
    let views = project.parts.get::<ModelViews>()?;
    let view = target.view.and_then(|view| views.get(view).ok());
    let decorator = Decorator {
        settings,
        meta: project.parts.get::<ModelMeta>()?,
        kind: doc.place(first).map_or("FLVER", |place| meta_kind(place.0)),
        references: References { project, words: &words, doc, object: first },
        search: view.and_then(|view| Search::new(&view.page.properties.text, view.page.properties.exact)),
        found: RefCell::default(),
    };
    let is_searched = decorator.search.is_some();
    let edge = target
        .view
        .filter(|_| target.objects.len() == 1 && decorator.kind == "EDGE")
        .zip(project.documents().version(doc.id));
    let rows = rows_of(
        objects[0],
        &RowOptions {
            starts_open: is_searched || settings.ModelEditor_Properties_Auto_Open_Tree,
            read_only: doc.is_edge_of_map() && doc.index(ObjectKind::Edge, first).is_some(),
            others: &objects[1..],
            hidden: Some(&|owner, field| decorator.is_hidden(owner, field)),
            each: Some(&|of, row| {
                decorator.decorate(of, row);
                if let (Some((view, revision)), Some(index), "Edges") = (edge, of.index, &*of.field.name) {
                    let entry = FrameEntry { view, id: doc.id, revision, object: first, index };
                    row.decorations.push(Decoration::Custom { name: "model/frame-edge".into(), data: json!(entry) });
                }
            }),
            ..RowOptions::new(&words, open)
        },
    );
    Ok(match is_searched {
        true => Search::filter(rows, &decorator.found.borrow(), open),
        false => rows,
    })
}

/// The folder in `Assets/MODEL` with the names of the fields.
fn meta_kind(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Clm2 => "CLM2",
        ObjectKind::Hkxpwv => "HKXPWV",
        ObjectKind::Edge => "EDGE",
        ObjectKind::Grass => "GRASS",
        ObjectKind::Acb => "ACB",
        _ => "FLVER",
    }
}

impl Decorator<'_> {
    fn is_hidden(&self, owner: &dyn Object, field: &FieldDesc) -> bool {
        let class = || self.meta.class(self.kind, &owner.object_type().name);
        !self.settings.ModelEditor_Properties_Enable_Mesh_Fields
            && class().is_some_and(|class| class.is_mesh_data(&field.name))
    }

    fn decorate(&self, of: &FieldOfRow, row: &mut PropertyRow) {
        let meta =
            self.meta.class(self.kind, &of.owner.object_type().name).and_then(|class| class.field(&of.field.name));
        let name = match meta {
            Some(meta) if self.settings.ModelEditor_Properties_Enable_Commmunity_Names => &meta.name,
            _ => &*of.field.name,
        };
        row.label = match (of.index, of.value) {
            (None, _) => name.to_owned(),
            (Some(index), Some(_)) => format!("{name}[{index}]"),
            (Some(index), None) => format!("{name}: {index}"),
        };
        row.help = meta.map(|meta| meta.description.clone()).unwrap_or_default();
        show_flags(of, row);
        self.references.add(of, meta, row);
        let data = json!({ "type": type_name(of), "shown": self.settings.ModelEditor_Properties_Enable_Type_Column });
        // First, as the column of C#
        row.decorations.insert(0, Decoration::Custom { name: "model/type".to_owned(), data });
        if self.search.as_ref().is_some_and(|search| search.finds(of, row)) {
            self.found.borrow_mut().insert(row.path.clone());
        }
    }
}

/// The type as C# writes it.
fn type_name(of: &FieldOfRow) -> String {
    of.ty.required().to_string()
}

/// Flags can be set one by one. C# has a list with one name for them, and a value of several flags isn't in it.
fn show_flags(of: &FieldOfRow, row: &mut PropertyRow) {
    let FieldType::Enum(ty) = of.ty.required() else { return };
    if !of.field.attributes.iter().any(|attribute| attribute.name == "Flags") {
        return;
    }
    let Some(value) = of.value.and_then(convert_to_i64) else { return };
    let options = ty.options.iter().filter(|option| option.value != 0);
    let choice = |option: &sb_fields::EnumOption| Choice {
        value: option.value.to_string(),
        label: short_name(&option.name).to_owned(),
    };
    row.widget = Widget::Flags { options: Options::Inline(options.map(choice).collect()) };
    row.cells[0].text = vec![value.to_string()];
}
