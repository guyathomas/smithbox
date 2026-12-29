//! Check both sides of NVC links only for neighbours that are loaded in the editor.
//! A missing or unreadable baseline does not hide issues found in the edited files.
use super::data::{self, Body, Source};
use ed_map::{
    companion::{legacy, navigation},
    session::{FileKind, MapSession},
};
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_navmesh::{
    nav_model::{self, NavIssue, NavIssueSeverity},
    nav_ngp, nav_nvm, nav_rules,
};
use serde::Serialize;
use std::collections::HashMap;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
pub struct Issue {
    pub error: bool,
    pub inherited: bool,
    pub code: String,
    pub file: String,
    pub args: Vec<String>,
    pub map: Option<String>,
    pub entry: Option<usize>,
    pub face: Option<usize>,
    pub gate: Option<usize>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub errors: usize,
    pub warnings: usize,
    pub inherited: usize,
    pub stale: bool,
    pub baseline_error: Option<String>,
    pub issues: Vec<Issue>,
}

fn neighbours(project: &Project, source: &Source) -> Result<Vec<(String, DocId)>> {
    let Body::Havok(snapshot) = &source.body else { return Ok(Vec::new()) };
    let maps = project.parts.get::<MapSession>()?.maps();
    Ok(maps
        .iter()
        .filter(|map| {
            map.id() != source.id
                && map.files().iter().any(|file| file.kind == FileKind::Navmesh)
                && snapshot.data().nvcs.iter().any(|file| file.opposite(&source.name) == map.name())
        })
        .map(|map| (map.name().to_owned(), map.id()))
        .collect())
}

fn baseline(cx: &TaskContext, source: &Source, neighbours: &[(String, DocId)]) -> Result<Vec<NavIssue>> {
    match &source.body {
        Body::Havok(_) => {
            let Some(map) = navigation::vanilla(cx, &source.name)? else { return Ok(Vec::new()) };
            let mut others = HashMap::new();
            for (name, _) in neighbours {
                cx.check()?;
                if let Some(other) = navigation::vanilla(cx, name)? {
                    others.insert(name.as_str(), other);
                }
            }
            Ok(nav_rules::validate(&map, |id| others.get(id))?)
        }
        _ => Ok(match legacy::vanilla(cx, &source.name)? {
            Some(legacy::Data::Nvm(v)) => nav_nvm::validate(&v),
            Some(legacy::Data::Ngp(v)) => nav_ngp::validate(&v),
            None => Vec::new(),
        }),
    }
}

pub fn run(cx: &TaskContext, source: &Source) -> Result<Report> {
    let known = cx.read(|project| neighbours(project, source))?;
    let mut others = HashMap::new();
    let mut issues = match &source.body {
        Body::Havok(snapshot) => {
            for (name, map) in &known {
                cx.check()?;
                if let Some(other) = navigation::Snapshot::read(cx, *map)? {
                    others.insert(name.as_str(), other);
                }
            }
            nav_rules::validate(snapshot.data(), |id| others.get(id).map(navigation::Snapshot::data))?
        }
        Body::Nvm(_, v) => nav_nvm::validate(v),
        Body::Ngp(_, v) => nav_ngp::validate(v),
    };
    cx.check()?;
    let baseline_error = match baseline(cx, source, &known) {
        Ok(vanilla) => {
            nav_rules::mark_inherited(&mut issues, &vanilla);
            None
        }
        Err(error) => Some(error.message),
    };
    cx.check()?;
    if !cx.read(|project| {
        Ok(source.body.matches(project)
            && neighbours(project, source)? == known
            && others.values().all(|snapshot| snapshot.matches(project)))
    })? {
        return Err(data::stale());
    }
    let mut report = Report {
        errors: 0,
        warnings: 0,
        inherited: 0,
        stale: false,
        baseline_error,
        issues: Vec::with_capacity(issues.len()),
    };
    for issue in issues {
        let error = issue.severity == NavIssueSeverity::Error;
        if issue.is_inherited {
            report.inherited += 1
        } else if error {
            report.errors += 1
        } else {
            report.warnings += 1
        }
        let entry = if issue.map_id.as_ref().is_some_and(|id| id != &source.name) {
            None
        } else {
            issue.room.or_else(|| source.modern().ok()?.find_navmesh(issue.name_id? as i32))
        };
        report.issues.push(Issue {
            error,
            inherited: issue.is_inherited,
            code: format!("{:?}", issue.code),
            args: issue.args,
            file: issue.file,
            map: issue.map_id,
            entry,
            face: issue.face,
            gate: issue.gate,
        });
    }
    Ok(report)
}

#[derive(Default, Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub entries: usize,
    pub models: usize,
    pub files: usize,
    pub placeholders: usize,
    pub quartered: usize,
    pub n_faces: usize,
    pub o_faces: usize,
    pub connectors: usize,
    pub in_map: usize,
    pub connections: usize,
    pub cross_map: usize,
    pub uid: Option<u32>,
    pub name_base: String,
    pub gates: usize,
    pub nodes: usize,
    pub edges: usize,
    pub unbound: usize,
    pub entities: usize,
    pub mcp_rooms: Option<usize>,
    pub here_rooms: usize,
    pub here_edges: Option<usize>,
    pub ngp_version: u16,
    pub ngp_index: u8,
    pub vertices: usize,
}

pub fn summary(source: &Source) -> Summary {
    let mut result = Summary { entries: source.entries.len(), name_base: source.name.clone(), ..Default::default() };
    match &source.body {
        Body::Havok(s) => {
            let map = s.data();
            let models = map.models();
            result.models = models.len();
            result.placeholders = models.iter().filter(|m| map.is_placeholder(m)).count();
            result.quartered = models.iter().filter(|m| !m.quarters.is_empty()).count();
            result.files = map.files.len();
            for (i, entry) in map.navmeshes().iter().enumerate() {
                let count = source.face_count(i);
                match nav_model::set_of(entry, map.profile) {
                    nav_model::NavmeshSet::N => result.n_faces += count,
                    nav_model::NavmeshSet::O => result.o_faces += count,
                }
                result.gates += entry.gate_nodes.len();
            }
            result.connectors = map.connectors().len();
            result.in_map = map.connectors().iter().map(|c| c.nav_mesh_connections.len()).sum();
            result.connections = map.nvcs.len();
            result.cross_map =
                map.nvcs.iter().flat_map(|f| &f.nvc.connectors).map(|c| c.nav_mesh_connections.len()).sum();
            result.uid = nav_model::map_uid(&map.nva);
            result.name_base = map.name_base.clone();
        }
        Body::Nvm(_, v) => {
            result.models = v.rooms.len();
            result.files = v.files.len();
            result.unbound = v.rooms.iter().filter(|r| r.file.is_none()).count();
            result.n_faces = (0..v.rooms.len()).filter_map(|r| v.nvm(r)).map(|f| f.triangles.len()).sum();
            result.entities = (0..v.rooms.len()).filter_map(|r| v.nvm(r)).map(|f| f.entities.len()).sum();
            if let Some(mcp) = &v.mcp {
                result.mcp_rooms = Some(mcp.rooms.len());
                result.here_rooms = mcp.rooms.iter().filter(|r| r.map_id == v.map_uid).count();
            }
            result.here_edges = v.mcg.as_ref().map(|g| g.edges.iter().filter(|e| e.map_id == v.map_uid).count());
            result.nodes = v.mcg.as_ref().map_or(0, |g| g.nodes.len());
            result.edges = v.mcg.as_ref().map_or(0, |g| g.edges.len());
            result.uid = Some(v.map_uid);
        }
        Body::Ngp(_, v) => {
            result.models = v.parts.len();
            result.files = 1;
            result.n_faces = v.ngp.meshes.iter().map(|m| m.faces.len()).sum();
            result.gates = v.ngp.gates.len();
            result.edges = v.ngp.gate_links.len();
            result.ngp_version = v.ngp.version as u16;
            result.ngp_index = v.ngp.map_index();
            result.vertices = v.ngp.meshes.iter().map(|m| m.vertices.len()).sum();
            result.uid = Some(v.ngp.map_id);
        }
    }
    result
}
