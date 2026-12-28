//! Match exact entries first, then the material the game's short-name lookup would use.
//! A loose binder or a JSON set might contain only changed files. Only a binder read from a
//! project's own folder can imply deletions.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_assets::{Matbin, Mtd};
use sb_containers::unwrap_dcx;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_core::merge::editor::Analyse;
use sb_core::merge::source::{parts, Source};
use sb_core::merge::{other_project, MergeFrom};
use sb_io::SoulsFile;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_settings::{json::decode, Localization, Settings};

use super::{engine, Analysis, Destination, Mode, Record, Target};
use crate::bank::{MaterialBank, VanillaMaterials};
use crate::containers::Containers;
use crate::edit::MaterialViews;
use crate::material::{is_blank, name_key, same_name, Material, MaterialJson, MaterialSource, SetJson};

fn norm(key: &str) -> String {
    key.replace('\\', "/").to_lowercase()
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct Identity(MaterialSource, String, String);

impl Record {
    fn identity(&self) -> Identity {
        let key = if self.binder.is_empty() { self.name() } else { &self.key };
        Identity(self.source(), norm(&self.binder), norm(key))
    }
}

struct Index {
    files: IndexMap<Identity, Record>,
    names: HashMap<(MaterialSource, Vec<u16>), Identity>,
}

impl Index {
    fn new(records: Vec<Record>) -> Self {
        let mut files = IndexMap::new();
        let mut names = HashMap::new();
        for file in records {
            let key = file.identity();
            names.insert((file.source(), name_key(file.name())), key.clone());
            files.insert(key, file);
        }
        Self { files, names }
    }

    fn named(&self, file: &Record) -> Option<&Record> {
        self.files.get(self.names.get(&(file.source(), name_key(file.name())))?)
    }
}

struct Snapshot {
    destinations: Arc<[Destination]>,
    selected: Option<DocId>,
    containers: Containers,
    mine: Vec<Record>,
    vanilla: Vec<Record>,
}

impl Snapshot {
    fn new(project: &Project, view: u32) -> Result<Self> {
        let bank = project.parts.get::<MaterialBank>()?;
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let selected = project.parts.get::<MaterialViews>()?.get(view)?.selection().binder;
        let mut mine = vec![];
        let mut destinations = vec![];
        for binder in bank.binders() {
            let path: Arc<str> = binder.path.as_str().into();
            destinations.push(Destination { path: path.to_string(), source: binder.source, doc: binder.doc });
            for file in binder.files() {
                if let Some(material) = file.material() {
                    mine.push(Record {
                        binder: path.clone(),
                        key: file.key.clone(),
                        id: Some(file.id),
                        material: material.clone(),
                        display_name: None,
                    });
                }
            }
        }
        let vanilla = project
            .parts
            .get::<VanillaMaterials>()?
            .records()
            .map(|(binder, key, material)| Record {
                binder: binder.into(),
                key: key.clone(),
                id: None,
                material: material.clone(),
                display_name: None,
            })
            .collect();
        Ok(Self {
            containers: Containers::new(game, &project.shared.get::<Settings>())?,
            selected,
            destinations: destinations.into(),
            mine,
            vanilla,
        })
    }

    fn binder(&self, source: MaterialSource, name: &str) -> Option<Arc<str>> {
        self.mine
            .iter()
            .chain(&self.vanilla)
            .find(|file| {
                let filename = file.binder.rsplit(['/', '\\']).next().unwrap_or_default();
                file.source() == source && same_name(filename, name)
            })
            .map(|file| file.binder.clone())
    }
}

#[derive(Default)]
struct Incoming {
    records: IndexMap<Identity, Record>,
    complete: HashSet<(MaterialSource, String)>,
    unreadable: HashSet<Identity>,
}

impl Incoming {
    fn add(&mut self, plan: &mut Analysis, file: Record) {
        if let Some(previous) = self.records.insert(file.identity(), file) {
            plan.notice(
                format!("{}: repeated in the source, using the last entry", previous.name()),
                previous.key.as_ref(),
            );
        }
    }

    fn json(&mut self, text: &str, fallback: &str, plan: &mut Analysis, words: &Localization) -> Result<()> {
        let invalid = || AppError::invalid(words.get("MAT_Merge_Source_Not_Json"));
        let read = |json: MaterialJson, binder: &str, key: &str| -> Result<Record> {
            let name = if !is_blank(&json.name) {
                json.name.clone()
            } else if !key.is_empty() {
                parts(key).0.to_owned()
            } else {
                fallback.to_owned()
            };
            let file = json
                .to_material()
                .map_err(|param| AppError::invalid(words.format("MAT_Merge_Source_Bad_Param", &[&param])))?;
            let binder = if is_blank(key) || is_blank(binder) { "" } else { binder };
            Ok(Record {
                binder: binder.into(),
                key: key.into(),
                display_name: Some(name),
                id: None,
                material: Arc::new(file),
            })
        };
        if let Some(json) = MaterialJson::from_text(text) {
            self.add(plan, read(json, "", "")?);
            return Ok(());
        }
        let set = SetJson::from_text(text).filter(|set| !set.materials.is_empty()).ok_or_else(invalid)?;
        for entry in set.materials {
            match entry.material.ok_or_else(invalid).and_then(|json| read(json, &entry.binder, &entry.key)) {
                Ok(file) => self.add(plan, file),
                Err(error) => plan.problem(&entry.key, error),
            }
        }
        Ok(())
    }

    fn binder(
        &mut self,
        snapshot: &Snapshot,
        plan: &mut Analysis,
        path: &str,
        data: &[u8],
        whole: Option<MaterialSource>,
    ) -> Result<()> {
        let (data, _) = unwrap_dcx(data, &snapshot.containers.options)?;
        let (mut binder, _) = snapshot.containers.read(&data, data.starts_with(b"BND3"))?;
        let mut paths = HashMap::<MaterialSource, Arc<str>>::new();
        for file in binder.files_mut() {
            let key = file.name.as_deref().unwrap_or_default();
            let lower = key.to_lowercase();
            let source = if lower.contains(".matbin") {
                MaterialSource::Matbin
            } else if lower.contains(".mtd") {
                MaterialSource::Mtd
            } else {
                continue;
            };
            let binder = paths.entry(source).or_insert_with(|| {
                if whole.is_some() {
                    path.into()
                } else {
                    snapshot.binder(source, path).unwrap_or_default()
                }
            });
            let read = || -> Result<Material> {
                let (data, _) = unwrap_dcx(&file.bytes, &snapshot.containers.options)?;
                Ok(Material::read(source, &data)?)
            };
            match read() {
                Ok(material) => self.add(
                    plan,
                    Record {
                        binder: binder.clone(),
                        key: key.into(),
                        material: Arc::new(material),
                        id: None,
                        display_name: None,
                    },
                ),
                Err(error) => {
                    self.unreadable.insert(Identity(source, norm(binder), norm(key)));
                    plan.problem(key, error);
                }
            }
        }
        if let Some(kind) = whole {
            self.complete.insert((kind, norm(path)));
        }
        Ok(())
    }

    fn loose(&mut self, cx: &TaskContext, snapshot: &Snapshot, args: &Analyse, plan: &mut Analysis) -> Result<()> {
        let source = Source::read(cx, &args.from, &[], |_| true)?;
        let words = cx.shared().get::<Localization>();
        plan.source = source.name.clone();
        let bytes = source.bytes(&source.paths[0])?;
        let (name, ext) = parts(&source.name);
        if ext.eq_ignore_ascii_case("json") {
            return self.json(&decode(&bytes), name, plan, &words);
        }
        let invalid = || AppError::invalid(words.get("MAT_Merge_Source_Not_Material"));
        let (data, _) = unwrap_dcx(&bytes, &snapshot.containers.options)?;
        if data.starts_with(b"BND3") || data.starts_with(b"BND4") {
            self.binder(snapshot, plan, &source.name, &data, None)?;
            if self.records.is_empty() && self.unreadable.is_empty() {
                return Err(invalid());
            }
        } else {
            let kind = if Matbin::is(&data) {
                MaterialSource::Matbin
            } else if Mtd::is(&data) {
                MaterialSource::Mtd
            } else {
                return Err(invalid());
            };
            self.add(
                plan,
                Record {
                    binder: "".into(),
                    key: source.name.into(),
                    display_name: None,
                    id: None,
                    material: Arc::new(Material::read(kind, &data)?),
                },
            );
        }
        Ok(())
    }

    fn project(&mut self, cx: &TaskContext, snapshot: &Snapshot, guid: &str, plan: &mut Analysis) -> Result<()> {
        let model = other_project(cx, guid)?;
        plan.source = model.descriptor.project_name;
        for (source, kind) in [(MaterialSource::Mtd, FileKind::Mtds), (MaterialSource::Matbin, FileKind::Matbins)] {
            for entry in model.locator.list(kind) {
                cx.check()?;
                cx.message(entry.path.as_str());
                let path = entry.path.as_str();
                match model.files.project().try_read(&entry.path) {
                    Ok(None) => {}
                    Ok(Some(data)) => {
                        if let Err(error) = self.binder(snapshot, plan, path, &data, Some(source)) {
                            plan.problem(path, error);
                        }
                    }
                    Err(error) => plan.problem(path, error),
                }
            }
        }
        Ok(())
    }
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<Analysis> {
    let snapshot = cx.read(|project| Snapshot::new(project, args.view))?;
    let mut incoming = Incoming::default();
    let mut plan = Analysis::new("");
    match &args.from {
        MergeFrom::Project { guid } => incoming.project(cx, &snapshot, guid, &mut plan)?,
        MergeFrom::File { .. } => incoming.loose(cx, &snapshot, args, &mut plan)?,
        MergeFrom::Folder { .. } => return Err(AppError::invalid("Select a material, binder or JSON export")),
    }
    let mine = Index::new(snapshot.mine);
    let vanilla = Index::new(snapshot.vanilla);
    let destinations = snapshot.destinations;
    let mut add = |m: Option<&Record>, theirs: Option<&Record>, v: Option<&Record>, name_taken| {
        let file = theirs.or(m).expect("a difference has a material on at least one side");
        let options = || destinations.iter().filter(|dest| dest.source == file.source());
        let mut destination = None;
        for offered in [theirs, m, v].into_iter().flatten() {
            if let Some(found) = options().find(|dest| norm(&dest.path) == norm(&offered.binder)) {
                destination = Some(found.doc);
                break;
            }
        }
        let destination = destination.or_else(|| {
            options().find(|dest| Some(dest.doc) == snapshot.selected).or_else(|| options().next()).map(|d| d.doc)
        });
        let mut target = Target {
            vanilla: v.map(|game| game.material.clone()),
            mine: m.cloned(),
            theirs: theirs.cloned(),
            destinations: destinations.clone(),
            destination,
            name_taken,
            included: true,
            can_combine: false,
            mode: Mode::Merge,
            reason: None,
        };
        let items = engine::compare(&mut target, v.map(|file| file.material.as_ref()), args);
        let label = format!("{} · {} · {}", file.name(), file.source().name(), m.unwrap_or(file).binder);
        plan.add(label.trim_end_matches([' ', '·']), target, items);
    };
    for (i, (key, file)) in incoming.records.iter().enumerate() {
        cx.progress(i, incoming.records.len())?;
        let exact = mine.files.get(key);
        let m = exact.or_else(|| mine.named(file));
        let name_taken = m.is_some() && exact.is_none() && !file.binder.is_empty();
        let v = match m {
            Some(m) => vanilla.files.get(&m.identity()),
            None => vanilla.files.get(key).or_else(|| vanilla.named(file)),
        };
        add(m, Some(file), v, name_taken);
    }
    for (key, file) in &mine.files {
        if incoming.complete.contains(&(key.0, key.1.clone()))
            && !incoming.records.contains_key(key)
            && !incoming.unreadable.contains(key)
        {
            if let Some(game) = vanilla.files.get(key) {
                add(Some(file), None, Some(game), false);
            }
        }
    }
    Ok(plan)
}
