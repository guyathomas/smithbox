//! Queue the same editor selections and property searches as a desktop
//! link. Keep typed keys until the target has been resolved in the bank.
use super::*;
use ed_param::edit_core::ParamViews;
use ed_text::ui::TextViews;
use sb_contract::{event::Navigate, DocId, Event};

fn focus(p: &Project, command: &str) {
    p.emit(Event::Navigate(Navigate { project: p.id, command: command.into() }));
}

fn map(p: &mut Project, arguments: &[&str]) {
    if session::navigate(p, arguments).is_ok() {
        let command = if arguments.first() == Some(&"propsearch") {
            format!("map/{}", arguments.join("/"))
        } else {
            "map".into()
        };
        focus(p, &command);
    }
}

pub(in super::super) fn open_resource(p: &mut Project, r: OpenResourceRequest) {
    let Some(resource) = r.resource else { return };
    if game(p) == Some(resource.game()) && resource.r#type() == Resource::Map && !resource.name.is_empty() {
        map(p, &["load", &resource.name]);
    }
}

enum Selection {
    Param(DocId, Option<u32>),
    File(u32, DocId),
    Text(u32),
    Map(String),
    Entity(String, String, &'static str),
}

fn resolve(p: &Project, resource: &EditorResource, key: PrimaryKey) -> Option<Selection> {
    if key.index < 0 {
        return None;
    }
    let file = files(p, resource).into_iter().find(|file| file.path() == key.file)?;
    let index = key.index as usize;
    match (file, key.namespace(), key.id) {
        (File::Param(doc), KeyNamespace::Unspecified, None) => Some(Selection::Param(doc.id, None)),
        (File::Param(doc), KeyNamespace::Unspecified, Some(Id::IntId(id))) => {
            let i = doc.rows_with_id(id.try_into().ok()?).nth(index)?;
            Some(Selection::Param(doc.id, Some(doc.row_uid(i))))
        }
        (File::Text(text), KeyNamespace::Unspecified, None) => Some(Selection::File(text.container, text.doc.id)),
        (File::Text(text), KeyNamespace::Unspecified, Some(Id::IntId(id))) => {
            let i = text.doc.with_id(id.try_into().ok()?).nth(index)?;
            Some(Selection::Text(*text.doc.uids().get(i)?))
        }
        (File::Map(name, _), _, None) => Some(Selection::Map(name)),
        (File::Map(name, _), ns, Some(Id::StrId(entry))) => {
            let kind = match ns {
                KeyNamespace::MapPart => "Part",
                KeyNamespace::MapRegion => "Region",
                KeyNamespace::MapEvent => "Event",
                _ => return None,
            };
            Some(Selection::Entity(name, entry, kind))
        }
        _ => None,
    }
}

impl Selection {
    fn open(self, p: &mut Project) -> sb_contract::Result<()> {
        match self {
            Self::Param(doc, row) => {
                let v = p.parts.get::<ParamViews>()?.active();
                ParamViews::activate(p, v)?;
                ParamViews::update(p, v, |view| {
                    view.select_param(doc);
                    if row.is_some() {
                        view.select_row(row);
                    }
                })?;
                focus(p, "param");
            }
            Self::File(container, doc) => {
                let v = p.parts.get::<TextViews>()?.active();
                TextViews::select_container(p, v, container)?;
                TextViews::select_fmg(p, v, doc)?;
                focus(p, "text");
            }
            Self::Text(entry) => {
                let v = p.parts.get::<TextViews>()?.active();
                TextViews::reveal_entry(p, v, entry)?;
                focus(p, "text");
            }
            Self::Map(name) => map(p, &["select", &name]),
            Self::Entity(name, entry, kind) => map(p, &["select", &name, &entry, kind]),
        }
        Ok(())
    }
}

pub(in super::super) fn open_object(p: &mut Project, r: OpenObjectRequest) {
    let (Some(resource), Some(key)) = (r.resource, r.key) else { return };
    if let Some(target) = resolve(p, &resource, key) {
        if let Err(e) = target.open(p) {
            tracing::debug!("Soapstone selection declined: {e}");
        }
    }
}

pub(in super::super) fn open_search(p: &mut Project, r: OpenSearchRequest) {
    let (Some(resource), Some(kind), Some(search)) = (r.resource, r.result_type, r.search) else { return };
    if game(p) != Some(resource.game())
        || resource.r#type() != Resource::Map
        || kind.file != MAP
        || kind.category() != PrimaryKeyCategory::Entry
    {
        return;
    }
    let Some(first) = search.all_of_any_conditions.first().and_then(|group| group.conditions.first()) else { return };
    if first.r#type() != PropertyComparisonType::Equal {
        return;
    }
    let Some(value) = first.value.as_ref().and_then(|v| v.value.as_ref()) else { return };
    let value = query::print(value);
    if first.key.contains('/') || value.contains('/') {
        return;
    }
    let mut args = vec!["propsearch", first.key.as_str(), value.as_str()];
    if r.open_first_result {
        args.push("selectFirstResult");
    }
    map(p, &args);
}
