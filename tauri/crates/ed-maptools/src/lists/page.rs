use std::collections::{BTreeMap, HashSet};

use ed_map::session::{EntityKind, MapSession, OpenMap};
use sb_contract::{DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_maps::read::{entity_id, map_alias, map_names};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{bank, closed, edit::enemies, file, formats::owner, Content, ListKind};

#[derive(Deserialize, TS)]
pub(super) struct OfKind {
    kind: ListKind,
}

#[derive(Serialize, TS)]
pub(super) struct ListFile {
    name: String,
    path: String,
    map: Option<String>,
    doc: Option<DocId>,
    version: Option<u32>,
    mission_name: Option<String>,
    dirty: bool,
}

pub(super) fn files(project: &Project, args: OfKind) -> Result<Vec<ListFile>> {
    let model = project.parts.get::<ProjectModel>()?;
    let names: HashSet<_> = map_names(model).into_iter().collect();
    let missions = project.parts.get::<ed_param::bank::ParamBanks>().ok().and_then(|b| b.primary.get("MissionParam"));
    let mut result = BTreeMap::new();
    let mut insert = |path: &sb_project::vfs::VfsPath, name: &str, doc: Option<DocId>| {
        let map = if args.kind == ListKind::Entry {
            owner(model.descriptor.project_type, name).filter(|s| names.contains(s.as_str()))
        } else {
            None
        };
        let mission_name = if args.kind == ListKind::Threads {
            missions.and_then(|p| {
                let row = p.rows_with_id(name.parse().ok()?).next()?;
                p.param().rows()[row].name.clone()
            })
        } else {
            None
        };
        result.insert(
            (name.to_owned(), path.key().to_owned()),
            ListFile {
                name: name.to_owned(),
                path: path.as_str().to_owned(),
                map,
                doc,
                version: doc.and_then(|d| project.documents().version(d)),
                mission_name,
                dirty: doc.is_some_and(|d| project.documents().is_unsaved(d)),
            },
        );
    };
    for entry in model.locator.list(args.kind.kind()) {
        insert(&entry.path, &entry.name, None)
    }
    if let Some(b) = bank(project) {
        for (&doc, f) in &b.0 {
            if f.kind == args.kind {
                insert(&f.path, f.path.file_name().split('.').next().unwrap_or_default(), Some(doc))
            }
        }
    }
    Ok(result.into_values().collect())
}

#[derive(Deserialize, TS)]
pub(super) struct Show {
    doc: DocId,
    map: Option<String>,
    #[serde(default)]
    filter: String,
    #[serde(default)]
    start: u32,
    count: u32,
    #[serde(default)]
    raw: bool,
    #[serde(default)]
    hide_blank: bool,
}

#[derive(Serialize, TS)]
pub(super) struct ListPage {
    doc: DocId,
    requested_map: Option<String>,
    version: u32,
    dirty: bool,
    new: bool,
    owner: Option<Owner>,
    maps: Vec<ListMap>,
    rows: Vec<Row>,
    total: u32,
    text: Option<String>,
    default_path: Option<String>,
}

#[derive(Serialize, TS)]
struct ListMap {
    map: String,
    alias: String,
    block: Option<u8>,
    count: u32,
    loaded: Option<u32>,
    matches: bool,
    missing: u32,
    past: u32,
}

#[derive(Serialize, TS, Clone)]
struct Object {
    doc: DocId,
    view: u32,
    id: u32,
    name: String,
}

impl Object {
    fn new(map: &OpenMap, id: u32) -> Self {
        Self { doc: map.id(), view: map.view(), id, name: map.name_of(id).into_owned() }
    }
}

#[derive(Serialize, TS)]
struct Owner {
    map: String,
    alias: String,
    loaded: bool,
    object: Option<Object>,
    invasion: Option<u32>,
    assumed: bool,
    default: bool,
}

#[derive(Serialize, TS)]
#[serde(tag = "kind")]
enum Row {
    Load { row: u32, path: String, comment: String, enabled: Option<bool> },
    Entry { row: u32, path: String, value: String, source: Option<String>, blank: bool },
    Tokens { row: u32, id: i32, enemy: Option<Object>, expected: Option<i32>, param_loaded: bool, name: Option<String> },
    Threads { row: u32, map: String, index: u32, slots: [u8; 3], enemy: Option<Object> },
}

fn entry_owner(model: &ProjectModel, session: &MapSession, name: &str) -> Option<Owner> {
    let map = owner(model.descriptor.project_type, name)?;
    if !map_names(model).contains(&map.as_str()) {
        return None;
    }
    let loaded = session.find(&map);
    let id = name.get(1..)?.split('_').next()?.parse::<i64>().ok()?;
    let invasion = name.starts_with('i').then_some((id % 10000) as u32);
    let assumed = invasion.is_some() && model.descriptor.project_type == ProjectType::DS3;
    let object = loaded.and_then(|m| {
        let found = if let Some(n) = invasion {
            if assumed {
                m.of_kind(EntityKind::Region)
                    .map(|(i, _)| i)
                    .filter(|&i| m.fields(i).is_some_and(|o| o.object_type().name == "InvasionPoint"))
                    .nth(n as usize)
            } else {
                m.of_kind(EntityKind::AutoInvadePoint).nth(n as usize).map(|(i, _)| i)
            }
        } else {
            m.objects().iter().copied().find(|&i| m.fields(i).and_then(entity_id) == Some(id))
        };
        Some(Object::new(m, found?))
    });
    let default = loaded.is_some() && object.is_none() && name.starts_with('e') && id % 1000 == 999;
    Some(Owner {
        alias: map_alias(model, &map).to_owned(),
        map,
        loaded: loaded.is_some(),
        object,
        invasion,
        assumed,
        default,
    })
}

pub(super) fn show(project: &Project, args: Show) -> Result<ListPage> {
    let f = file(project, args.doc)?;
    let model = project.parts.get::<ProjectModel>()?;
    let session = project.parts.get::<MapSession>()?;
    let mut page = ListPage {
        doc: args.doc,
        requested_map: args.map.clone(),
        version: project.documents().version(args.doc).ok_or_else(closed)?,
        dirty: project.documents().is_unsaved(args.doc),
        new: f.saved.is_none(),
        owner: None,
        maps: Vec::new(),
        rows: Vec::new(),
        total: 0,
        text: None,
        default_path: None,
    };
    let filter = args.filter.to_lowercase();
    let accept = |s: &str| filter.is_empty() || s.to_lowercase().contains(&filter);
    let mut add = |make: &dyn Fn() -> Row| {
        if page.total >= args.start && page.rows.len() < args.count.min(500) as usize {
            page.rows.push(make())
        }
        page.total += 1;
    };
    match &*f.content {
        Content::Load(list) => {
            if args.raw {
                page.text = Some(list.text("\n"))
            }
            for (i, line) in list.lines.iter().enumerate() {
                if args.hide_blank && line.path.is_empty() && line.comment.is_empty() {
                    continue;
                }
                if accept(&line.path) || accept(&line.comment) {
                    add(&|| Row::Load {
                        row: i as u32,
                        path: line.path.clone(),
                        comment: line.comment.clone(),
                        enabled: if !line.path.is_empty() { Some(true) } else { line.disabled_path().map(|_| false) },
                    })
                }
            }
            page.default_path = Some(list.default_path());
        }
        Content::Entry { file: list, sources } => {
            page.owner = entry_owner(model, session, f.path.file_name().split('.').next().unwrap_or_default());
            for (i, path) in list.strings.iter().enumerate() {
                if accept(path) {
                    add(&|| Row::Entry {
                        row: i as u32,
                        path: path.clone(),
                        value: list.struct2s[i].unk1.to_string(),
                        source: sources.get(path).cloned().flatten(),
                        blank: matches!(sources.get(path), Some(None)),
                    })
                }
            }
        }
        Content::Tokens(t) => {
            let param =
                project.parts.get::<ed_param::bank::ParamBanks>().ok().and_then(|b| b.primary.get("PartsTokenParam"));
            for (map, ids) in &t.lists {
                let loaded = session.find(map);
                let matched = loaded.map(|m| enemies(m, true)).transpose()?;
                page.maps.push(ListMap {
                    map: map.clone(),
                    alias: map_alias(model, map).into(),
                    block: None,
                    count: ids.len() as u32,
                    loaded: matched.as_ref().map(|e| e.len() as u32),
                    missing: matched.as_ref().map_or(0, |v| v.len().saturating_sub(ids.len()) as u32),
                    past: matched.as_ref().map_or(0, |v| ids.len().saturating_sub(v.len()) as u32),
                    matches: matched.as_ref().is_some_and(|v| ids.iter().eq(v.iter().map(|(_, n)| n))),
                });
                if Some(map) != args.map.as_ref() && !(args.map.is_none() && page.maps.len() == 1) {
                    continue;
                }
                for (i, &id) in ids.iter().enumerate() {
                    let item = matched.as_ref().and_then(|v| v.get(i));
                    let enemy = loaded.zip(item).map(|(m, &(id, _))| Object::new(m, id));
                    let name = param.and_then(|p| {
                        let index = p.rows_with_id(id).next()?;
                        Some(p.param().rows()[index].name.as_deref().unwrap_or_default())
                    });
                    if accept(&id.to_string())
                        || enemy.as_ref().is_some_and(|e| accept(&e.name))
                        || name.is_some_and(accept)
                    {
                        add(&|| Row::Tokens {
                            row: i as u32,
                            id,
                            enemy: enemy.clone(),
                            expected: item.map(|v| v.1),
                            param_loaded: param.is_some(),
                            name: name.map(str::to_owned),
                        })
                    }
                }
            }
        }
        Content::Threads(t) => {
            let mut current = BTreeMap::new();
            for item in &t.maps {
                let map = &item.name;
                let loaded = session.find(map);
                let values = loaded.map(|m| enemies(m, false)).transpose()?;
                let indices = t.data.entries.iter().filter(|e| e.map_name() == *map).map(|e| e.index());
                page.maps.push(ListMap {
                    map: map.clone(),
                    alias: map_alias(model, map).into(),
                    block: Some(item.block),
                    count: indices.clone().count() as u32,
                    loaded: values.as_ref().map(|v| v.len() as u32),
                    missing: values.as_ref().map_or(0, |v| {
                        let present: HashSet<_> = indices.clone().collect();
                        (0..v.len() as u32).filter(|i| !present.contains(i)).count() as u32
                    }),
                    past: values
                        .as_ref()
                        .map_or(0, |v| indices.clone().filter(|&i| i >= v.len() as u32).count() as u32),
                    matches: values.as_ref().is_some_and(|v| indices.eq(0..v.len() as u32)),
                });
                if let Some((m, values)) = loaded.zip(values) {
                    current.insert(map, (m, values));
                }
            }
            for (i, entry) in t.data.entries.iter().enumerate() {
                let map = entry.map_name();
                if args.map.as_ref().is_some_and(|m| *m != map) {
                    continue;
                }
                let index = entry.index();
                let enemy = current.get(&map).and_then(|(m, v)| Some(Object::new(m, v.get(index as usize)?.0)));
                if accept(&map) || accept(&index.to_string()) || enemy.as_ref().is_some_and(|e| accept(&e.name)) {
                    add(&|| Row::Threads {
                        row: i as u32,
                        map: map.clone(),
                        index,
                        slots: [entry.slot5, entry.slot6, entry.slot12],
                        enemy: enemy.clone(),
                    })
                }
            }
        }
    }
    Ok(page)
}
