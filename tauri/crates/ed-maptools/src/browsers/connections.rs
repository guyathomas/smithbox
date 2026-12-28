//! ER connections share the placement rules with the inspector and game file check.
use super::*;
use ed_map::placement_rules::connects::{connects, target_name, Targets, MAX_FOREIGN_AREAS, MAX_TARGETS};
use sb_contract::{AppError, Part, TaskContext};
use sb_maps::read::{map_alias, maps, read_map, read_options, MapFile};
use sb_msb::er::parts::{ConnectCollision, PartData};
use sb_settings::Settings;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    time::Instant,
};
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
struct Link {
    object: Option<u32>,
    name: String,
    collision: Option<String>,
    state: u8,
    inverted: bool,
}

type Links = BTreeMap<String, Vec<Link>>;

fn insert(links: &mut Links, object: Option<u32>, name: &str, c: &ConnectCollision) {
    let target = target_name(c.map_id).unwrap_or_else(|| "-".into());
    links.entry(target).or_default().push(Link {
        object,
        name: name.into(),
        collision: c.collision_name.clone(),
        state: c.unk_t0a,
        inverted: c.unk_t0b,
    });
}
fn in_memory(map: &OpenMap) -> Links {
    let mut links = Links::new();
    for (object, part, c) in connects(map) {
        insert(&mut links, Some(object), &part.name, c);
    }
    links
}

#[derive(Clone, Default, Serialize, TS)]
struct Summary {
    read: usize,
    count: usize,
    failed: Vec<String>,
    seconds: f32,
}
#[derive(Default)]
struct Cache {
    serial: u32,
    summary: Option<Summary>,
    from: BTreeMap<String, Links>,
}
impl Part for Cache {}

/// Read into a new collection, publishing only a complete, still-current
/// scan. A cancellation keeps the older results usable.
pub(super) fn scan(cx: TaskContext, (): ()) -> Result<()> {
    let (project, serial) = cx.edit(|p| {
        let project = p.parts.get::<ProjectModel>()?.clone();
        if project.descriptor.project_type != ProjectType::ER {
            return Err(AppError::unsupported("Connection scans are available in Elden Ring."));
        }
        let serial = p.new_id();
        p.parts.get_or_default::<Cache>().serial = serial;
        Ok((project, serial))
    })?;
    let start = Instant::now();
    let files = maps(&project);
    let options = read_options(ProjectType::ER, &cx.shared().get::<Settings>());
    let mut from = BTreeMap::new();
    let mut summary = Summary::default();
    cx.progress(0, files.len())?;
    for (i, file) in files.iter().enumerate() {
        cx.check()?;
        // The locator also lists maps that do not exist in a sparse install.
        // An absent map is distinct from a present but unreadable MSB.
        if !project.files.fs().exists(&file.path) {
            cx.progress(i + 1, files.len())?;
            continue;
        }
        match read_map(&project, file, &options) {
            Ok(MapFile::ER(msb)) => {
                let mut links = Links::new();
                for part in msb.parts.entries {
                    if let PartData::ConnectCollision(c) = part.data {
                        insert(&mut links, None, &part.name, &c);
                        summary.count += 1;
                    }
                }
                from.insert(file.name.clone(), links);
                summary.read += 1;
            }
            _ => summary.failed.push(file.name.clone()),
        }
        cx.progress(i + 1, files.len())?;
    }
    summary.seconds = start.elapsed().as_secs_f32();
    cx.check()?;
    cx.edit(|p| {
        let cache = p.parts.get_mut::<Cache>()?;
        if cache.serial == serial {
            cache.summary = Some(summary);
            cache.from = from;
        }
        Ok(())
    })
}

#[derive(Serialize, TS)]
struct Group {
    map: String,
    alias: String,
    view: Option<u32>,
    back: Option<usize>,
    links: Vec<Link>,
}
#[derive(Serialize, TS)]
pub(super) struct Connections {
    map: String,
    alias: String,
    targets: usize,
    areas: usize,
    max_targets: usize,
    max_areas: usize,
    outgoing: Vec<Group>,
    incoming: Vec<Group>,
    summary: Option<Summary>,
}

pub(super) fn page(p: &Project, view: u32) -> Result<Option<Connections>> {
    let Some(map) = current(p, view)? else { return Ok(None) };
    let project = p.parts.get::<ProjectModel>()?;
    if project.descriptor.project_type != ProjectType::ER {
        return Ok(None);
    }
    let cache = p.parts.get::<Cache>().ok().filter(|c| c.summary.is_some());
    // An open map supersedes all its scanned rows, even when the last link was removed.
    let loaded = p
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .map(|m| (m.name(), (m.view(), in_memory(m))))
        .collect::<HashMap<_, _>>();
    let mut all = BTreeMap::new();
    if let Some(cache) = cache {
        all.extend(cache.from.iter().map(|(k, v)| (k.as_str(), v)));
    }
    all.extend(loaded.iter().map(|(&name, (_, links))| (name, links)));
    let group = |name: &str, links: &[Link], back: Option<usize>| Group {
        map: name.into(),
        alias: map_alias(project, name).into(),
        view: loaded.get(name).map(|(owner, _)| *owner),
        back,
        links: links.to_owned(),
    };
    let here = map.name();
    let own = &loaded[here].1;
    let outgoing = own
        .iter()
        .map(|(target, links)| {
            // If the destination was unreadable, its return path is unknown.
            let back = all.get(target.as_str()).map(|links| links.get(here).map_or(0, Vec::len));
            group(target, links, back)
        })
        .collect();
    let incoming = all
        .iter()
        .filter_map(|(&source, links)| {
            let back = own.get(source).map_or(0, Vec::len);
            Some(group(source, links.get(here)?, Some(back)))
        })
        .collect();
    let usage = Targets::of(map, None);
    Ok(Some(Connections {
        map: here.into(),
        alias: map_alias(project, here).into(),
        targets: usage.maps.len(),
        areas: usage.areas.len(),
        max_targets: MAX_TARGETS,
        max_areas: MAX_FOREIGN_AREAS,
        incoming,
        outgoing,
        summary: cache.and_then(|c| c.summary.clone()),
    }))
}
