//! Soapstone keys have logical paths, independent of disk layout and DCX.
//! Only resolve names in the already indexed project. Never treat a
//! client-supplied path as a file to open.
pub(super) mod fmg;
mod navigation;
mod query;
mod values;

use super::*;
use ed_map::session::{self, EntityKind, MapSession, MapViews, OpenMap};
use ed_param::bank::{ParamBanks, ParamDoc};
use ed_text::text_core::TextBanks;
use internal::{primary_key::Id, property_value::Value as Scalar};
pub(super) use navigation::{open_object, open_resource, open_search};
use prost::Message;
use query::Filter;
use sb_contract::ProjectType;
use sb_core::app_host;
use sb_maps::read::MapEntry;
use std::collections::HashMap;
use tokio_util::sync::CancellationToken;
use tonic::Status;
use values::Element;
use EditorResourceType as Resource;

const PARAM: &str = "param/GameParam/{0}.param";
const MAP: &str = "map/mapstudio/{0}.msb";
const TEXT: &str = "msg/{0}/{1}.fmg";

pub(super) fn game(p: &Project) -> Option<FromSoftGame> {
    use FromSoftGame::*;
    Some(match app_host::descriptor(p).ok()?.project_type {
        ProjectType::DES => DemonsSouls,
        ProjectType::DS1 => DarkSoulsPtde,
        ProjectType::DS1R => DarkSoulsRemastered,
        ProjectType::DS2 => DarkSouls2,
        ProjectType::DS2S => DarkSouls2Sotfs,
        ProjectType::BB => Bloodborne,
        ProjectType::DS3 => DarkSouls3,
        ProjectType::SDT => Sekiro,
        ProjectType::ER => EldenRing,
        ProjectType::AC6 => ArmoredCore6,
        ProjectType::NR => Nightreign,
        _ => return None,
    })
}

pub(super) fn info(p: Option<&Project>, version: String) -> ServerInfoResponse {
    let mut info = ServerInfoResponse {
        id: "Smithbox".into(),
        version,
        server_path: std::env::current_exe().ok().map(|path| path.display().to_string()).unwrap_or_default(),
        ..Default::default()
    };
    let Some(p) = p else { return info };
    let Some(game) = game(p) else { return info };
    let Ok(desc) = app_host::descriptor(p) else { return info };
    let path = std::path::Path::new(&desc.project_path).join("project.json").display().to_string();
    let mut add = |kind: Resource, name: &str| {
        info.resources.push(EditorResource {
            r#type: kind.into(),
            game: game.into(),
            name: name.to_owned(),
            project_json_path: path.clone(),
            resource_path: String::new(),
        })
    };
    add(Resource::Project, "");
    if let Ok(session) = p.parts.get::<MapSession>() {
        for map in session.maps() {
            add(Resource::Map, map.name())
        }
    }
    if p.parts.get::<ParamBanks>().is_ok_and(|b| !b.primary.is_empty()) {
        add(Resource::Param, "")
    }
    if p.parts.get::<TextBanks>().is_ok() {
        add(Resource::Fmg, fmg::preferred(p, game).unwrap_or("Unspecified"))
    }
    info
}

fn matches_name(resource: &EditorResource, name: &str) -> bool {
    resource.name.is_empty() || resource.name == name
}
fn file_type(kind: Resource) -> Option<&'static str> {
    match kind {
        Resource::Param => Some(PARAM),
        Resource::Map => Some(MAP),
        Resource::Fmg => Some(TEXT),
        _ => None,
    }
}
fn namespace(kind: EntityKind) -> Option<(KeyNamespace, &'static str)> {
    Some(match kind {
        EntityKind::Part => (KeyNamespace::MapPart, "Part"),
        EntityKind::Region => (KeyNamespace::MapRegion, "Region"),
        EntityKind::Event => (KeyNamespace::MapEvent, "Event"),
        _ => return None,
    })
}

#[derive(Clone)]
enum File<'a> {
    Param(&'a ParamDoc),
    Map(String, Option<&'a OpenMap>),
    Text(fmg::Text<'a>),
}
fn files<'a>(p: &'a Project, resource: &EditorResource) -> Vec<File<'a>> {
    if game(p) != Some(resource.game()) {
        return vec![];
    }
    match resource.r#type() {
        Resource::Param => {
            p.parts.get::<ParamBanks>().map(|b| b.primary.docs().map(File::Param).collect()).unwrap_or_default()
        }
        Resource::Fmg => fmg::loaded(p, resource).into_iter().map(File::Text).collect(),
        Resource::Map => {
            let Ok(views) = p.parts.get::<MapViews>() else { return vec![] };
            let Ok(session) = p.parts.get::<MapSession>() else { return vec![] };
            let mut all = vec![];
            if let Ok(maps) = session::map_items(p, views.active()) {
                for map in maps.into_iter().filter(|m| matches_name(resource, &m.name)) {
                    let open = session.find(&map.name);
                    all.push(File::Map(map.name, open));
                }
            }
            for map in session.maps() {
                if matches_name(resource, map.name())
                    && !all.iter().any(|f| matches!(f,File::Map(name,_) if name==map.name()))
                {
                    all.push(File::Map(map.name().to_owned(), Some(map)));
                }
            }
            all
        }
        _ => vec![],
    }
}
impl File<'_> {
    fn path(&self) -> String {
        match self {
            Self::Param(doc) => format!("param/GameParam/{}.param", doc.name),
            Self::Map(name, _) => format!("map/mapstudio/{name}.msb"),
            Self::Text(text) => text.file(),
        }
    }
    fn element(&self) -> Element<'_> {
        match self {
            Self::Param(doc) => Element::Param(doc, None),
            Self::Map(name, _) => Element::Map(name, None),
            Self::Text(text) => Element::Text(*text, None),
        }
    }
    fn matches(&self, query: &Filter) -> bool {
        let element = self.element();
        let keys: &[&str] = match self {
            Self::Param(_) => &["Param"],
            Self::Map(..) => &["Map"],
            Self::Text(_) => &["Language", "FMG", "BaseFMG", "Category"],
        };
        keys.iter().all(|key| query.file(&element, key))
    }
}

pub(super) struct Search {
    pub(super) resource: Option<EditorResource>,
    kind: Option<PrimaryKeyType>,
    filter: Filter,
    properties: Vec<RequestedProperty>,
    limit: i32,
}
impl Search {
    pub(super) fn new(request: SearchObjectsRequest) -> Result<Self, Status> {
        Ok(Self {
            resource: request.resource,
            kind: request.result_type,
            filter: Filter::new(request.search.unwrap_or_default())?,
            properties: request.properties,
            limit: request.options.unwrap_or_default().max_results,
        })
    }
    pub(super) fn run(self, p: Option<&Project>, token: &CancellationToken) -> Result<SearchObjectsResponse, Status> {
        let mut output = Output::new(&self.properties, token);
        let (Some(p), Some(resource), Some(kind)) = (p, self.resource, self.kind) else {
            return Ok(Default::default());
        };
        if Some(kind.file.as_str()) != file_type(resource.r#type()) {
            return Ok(Default::default());
        }
        for file in files(p, &resource) {
            output.check()?;
            if !file.matches(&self.filter) {
                continue;
            }
            let path = file.path();
            let full = |size: usize| self.limit > 0 && size >= self.limit as usize;
            match kind.category() {
                PrimaryKeyCategory::File => {
                    output.add(PrimaryKey { file: path, ..Default::default() }, file.element())?;
                    if full(output.items.len()) {
                        break;
                    }
                }
                PrimaryKeyCategory::Entry => {
                    let found = file.visit(None, |id, ns, index, entry| {
                        output.check()?;
                        if self.filter.matches(&entry) {
                            output.add(
                                PrimaryKey { file: path.clone(), id: Some(id), namespace: ns.into(), index },
                                entry,
                            )?;
                        }
                        Ok(full(output.items.len()))
                    })?;
                    if found {
                        break;
                    }
                }
                _ => break,
            }
        }
        Ok(SearchObjectsResponse { results: output.items })
    }
}

pub(super) fn batch(
    p: Option<&Project>,
    resource: Option<EditorResource>,
    keys: Vec<PrimaryKey>,
    props: &[RequestedProperty],
    token: &CancellationToken,
) -> Result<Vec<GameObject>, Status> {
    let (Some(p), Some(resource)) = (p, resource) else { return Ok(vec![]) };
    let mut by_path = HashMap::new();
    for file in files(p, &resource) {
        if !matches!(file, File::Map(_, None)) {
            by_path.entry(file.path()).or_insert(file);
        }
    }
    let mut output = Output::new(props, token);
    for key in keys {
        output.check()?;
        let Some(file) = by_path.get(&key.file) else { continue };
        if key.id.is_none() {
            output.add(PrimaryKey { file: key.file, ..Default::default() }, file.element())?;
        } else {
            file.visit(Some(&key), |_, _, _, entry| {
                output.add(key.clone(), entry)?;
                Ok(false)
            })?;
        }
    }
    Ok(output.items)
}

struct Output<'a> {
    items: Vec<GameObject>,
    requested: &'a [RequestedProperty],
    token: &'a CancellationToken,
    bytes: usize,
}
impl<'a> Output<'a> {
    fn new(requested: &'a [RequestedProperty], token: &'a CancellationToken) -> Self {
        Self { items: vec![], requested, token, bytes: 0 }
    }
    fn check(&self) -> Result<(), Status> {
        if self.token.is_cancelled() {
            return Err(Status::cancelled("The request was cancelled."));
        }
        Ok(())
    }
    fn add(&mut self, key: PrimaryKey, element: Element<'_>) -> Result<(), Status> {
        const MAX: usize = 64 * 1024 * 1024;
        self.check()?;
        let mut properties = Vec::new();
        self.bytes += key.encoded_len() + 12;
        for request in self.requested {
            for value in element.property(&request.key) {
                if request.non_trivial_only && !query::non_trivial(&value) {
                    continue;
                }
                let property =
                    GameProperty { key: request.key.clone(), value: Some(PropertyValue { value: Some(value) }) };
                self.bytes += property.encoded_len() + 6;
                properties.push(property);
                if self.bytes > MAX {
                    break;
                }
            }
            if self.bytes > MAX {
                break;
            }
        }
        if self.bytes > MAX {
            return Err(Status::resource_exhausted("Request fewer properties or limit the search."));
        }
        self.items.push(GameObject { key: Some(key), properties });
        Ok(())
    }
}
