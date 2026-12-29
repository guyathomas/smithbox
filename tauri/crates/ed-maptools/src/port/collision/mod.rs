//! Collision layers have their own compendia and ID spaces. ER can use either
//! layer while Nightreign needs a high-detail collision for an MSB placement.
pub mod mesh;
use super::{
    config::Surfaces,
    game::Game,
    manifest::Manifest,
    pair::{PortPair, Route},
};
use sb_collision::{naming::Naming, shapes};
use sb_containers::{unwrap_dcx, BinderFile, Bxf4, DcxType};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_havok::{file::read_compendium, HavokCompendium, HavokDocument, HavokProfile};
use sb_io::Vector3;
use sb_project::project_model::containers_game;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub fn profile(game: ProjectType) -> Result<&'static HavokProfile> {
    HavokProfile::from_game(game.folder()).ok_or_else(|| AppError::unsupported(format!("No Havok profile for {game}.")))
}

pub fn compendium(game: &Game, files: &[BinderFile]) -> Result<Option<Arc<HavokCompendium>>> {
    let Some(f) =
        files.iter().find(|f| f.name.as_ref().is_some_and(|s| s.to_ascii_lowercase().contains(".compendium")))
    else {
        return Ok(None);
    };
    let (bytes, _) = unwrap_dcx(&f.bytes, &game.options)?;
    Ok(Some(Arc::new(read_compendium(&bytes, profile(game.kind)?)?)))
}

pub fn read(game: &Game, file: &BinderFile, types: Option<&Arc<HavokCompendium>>) -> Result<HavokDocument> {
    let (bytes, _) = unwrap_dcx(&file.bytes, &game.options)?;
    Ok(HavokDocument::read(&bytes, profile(game.kind)?, types)?)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}

struct Source {
    types: Option<Arc<HavokCompendium>>,
    files: BTreeMap<String, BinderFile>,
}
impl Source {
    fn open(game: &Game, path: &str) -> Result<Option<Self>> {
        if !game.exists(path) {
            return Ok(None);
        }
        let files = game.split(path)?;
        let types = compendium(game, &files)?;
        let mut by_name = BTreeMap::new();
        for file in files {
            if let Some(name) = &file.name {
                by_name.entry(file_name(name).to_lowercase()).or_insert(file);
            }
        }
        Ok(Some(Self { files: by_name, types }))
    }
}

struct Target {
    binder: Bxf4,
    sample: usize,
    folder: String,
    compression: DcxType,
    template: HavokDocument,
    // A duplicate leaf in separate folders is not an unambiguous replacement.
    existing: BTreeMap<String, Option<usize>>,
}
impl Target {
    fn open(cx: &TaskContext, game: &Game, path: &str, occupied: &mut BTreeSet<String>) -> Result<Option<Self>> {
        if !game.exists(path) {
            return Ok(None);
        }
        let binder = game.bxf(path)?;
        let types = compendium(game, &binder.files)?;
        let mut sample = None;
        let mut existing = BTreeMap::new();
        let mut template = None;
        for (i, file) in binder.files.iter().enumerate() {
            let Some(name) = &file.name else { continue };
            let key = file_name(name).to_lowercase();
            occupied.insert(key.clone());
            existing.entry(key).and_modify(|slot| *slot = None).or_insert(Some(i));
            if template.is_some() || !name.ends_with(".hkx.dcx") {
                continue;
            }
            let Some((dir, _)) = name.split_once('\\').filter(|(_, leaf)| !leaf.contains('\\')) else {
                continue;
            };
            if sample.is_none() {
                sample = Some((i, dir.to_owned(), unwrap_dcx(&file.bytes, &game.options)?.1));
            }
            cx.check()?;
            let doc = read(game, file, types.as_ref())?;
            if shapes::template_body(&doc.objects)?.is_some() {
                template = Some(doc);
            }
        }
        let Some((sample, folder, compression)) = sample else { return Ok(None) };
        let Some(template) = template else { return Ok(None) };
        Ok(Some(Self { binder, sample, folder, compression, template, existing }))
    }
    fn install(&mut self, manifest: &mut Manifest, header: &str, name: String, bytes: Vec<u8>) -> Result<()> {
        let key = name.to_lowercase();
        let full = format!("{}\\{name}", self.folder);
        let previous = match self.existing.get(&key) {
            Some(None) => return Err(AppError::conflict(format!("Ambiguous collision {name} in {header}."))),
            Some(Some(index)) => Some(&mut self.binder.files[*index]),
            None => None,
        };
        manifest.binder_member(header, &full, previous.as_deref(), &bytes)?;
        if let Some(file) = previous {
            file.bytes = bytes;
            return Ok(());
        }
        let sample = &self.binder.files[self.sample];
        let id = self
            .binder
            .files
            .iter()
            .map(|f| f.id)
            .max()
            .unwrap_or(-1)
            .checked_add(1)
            .ok_or_else(|| AppError::invalid("Out of collision binder IDs."))?;
        let file =
            BinderFile { flags: sample.flags, id, name: Some(full), bytes, compression_type: sample.compression_type };
        self.existing.insert(key, Some(self.binder.files.len()));
        self.binder.files.push(file);
        Ok(())
    }
}

#[derive(Default)]
pub struct Summary {
    pub numbers: BTreeMap<String, String>,
    pub boxes: BTreeMap<String, (Vector3, Vector3)>,
    pub rows: BTreeMap<u32, usize>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

pub struct Layers<'a> {
    pub input: &'a Game,
    pub output: &'a Game,
    pub source: &'a str,
    pub source_map: &'a str,
    pub target: &'a str,
    pub surfaces: &'a Surfaces,
    pub pair: PortPair,
}

impl Layers<'_> {
    pub fn build(
        &self,
        cx: &TaskContext,
        manifest: &mut Manifest,
        models: &BTreeSet<String>,
        mut write: impl FnMut(&str, Vec<u8>, Vec<u8>, &[BinderFile]) -> Result<()>,
    ) -> Result<Summary> {
        let mut result = Summary::default();
        let mut built = BTreeSet::new();
        let mut remapped = BTreeMap::<(u32, u32), usize>::new();
        let legacy = self.pair.route == Route::Ds3;
        let require_high = self.pair.target == ProjectType::NR;
        let src_naming = Naming::new(containers_game(self.pair.source)?);
        let naming = Naming::new(containers_game(self.pair.target)?);
        let path = |game: &Game, id: &str, layer: &str| format!("{}{layer}{}.hkxbhd", game.map_folder(id), &id[1..]);
        let mut sources = BTreeMap::new();
        for layer in ["l", "h"] {
            cx.check()?;
            let header = path(self.input, self.source, layer);
            if let Some(source) = Source::open(self.input, &header)? {
                sources.insert(layer, source);
            } else {
                result.warnings.push(format!("Missing source collision layer {header}."));
            }
        }
        // A placement uses one number for both layers. Neither layer may overwrite
        // a different collision that only exists in the other binder.
        let mut occupied = BTreeSet::new();
        let mut targets = BTreeMap::new();
        for layer in ["l", "h"] {
            let header = path(self.output, self.target, layer);
            if let Some(target) = Target::open(cx, self.output, &header, &mut occupied)? {
                targets.insert(layer, target);
            }
        }
        for layer in if require_high { ["h", "l"] } else { ["l", "h"] } {
            if !sources.contains_key(layer) && (!legacy || sources.is_empty()) {
                continue;
            }
            let header = path(self.output, self.target, layer);
            let Some(mut target) = targets.remove(layer) else {
                result.warnings.push(format!("Missing target collision template in {header}."));
                continue;
            };
            let (mut copied, mut rebuilt) = (0, 0);
            for model in models {
                cx.check()?;
                let id = model.get(1..).ok_or_else(|| AppError::invalid("Invalid collision name."))?;
                let find = |l: &str| {
                    let source = sources.get(l)?;
                    let name = src_naming.file_name(l, self.source, id).ok()?.to_lowercase();
                    Some((source, source.files.get(&name)?))
                };
                let other = if layer == "l" { "h" } else { "l" };
                let Some((source, file)) = find(layer).or_else(|| {
                    legacy
                        .then(|| find(other))
                        .flatten()
                        .inspect(|_| result.notes.push(format!("{model} {layer} built from {other}.")))
                }) else {
                    if (legacy && layer == "l") || (!legacy && layer == "h") {
                        result.warnings.push(format!("No source collision for {model} ({layer})."));
                    }
                    continue;
                };
                let number = manifest.model_number(self.target, self.source_map, model, |n| {
                    self.output.occupied_models.contains(&format!("h{n}")) || taken(naming, self.target, n, &occupied)
                })?;
                let made = read(self.input, file, source.types.as_ref())
                    .and_then(|doc| mesh::convert(&doc, &target.template, &number, self.surfaces, legacy));
                let made = match made {
                    Ok(v) => v,
                    Err(e) => {
                        result.warnings.push(format!("{model} {layer}: {e}"));
                        continue;
                    }
                };
                let bytes = self.output.pack(cx, made.bytes, target.compression)?;
                target.install(manifest, &header, naming.file_name(layer, self.target, &number)?, bytes)?;
                if made.copied {
                    copied += 1;
                } else {
                    rebuilt += 1;
                }
                for (id, count) in made.rows {
                    *result.rows.entry(id).or_default() += count;
                }
                for (remap, count) in made.changed {
                    *remapped.entry(remap).or_default() += count;
                }
                if !require_high || layer == "h" {
                    built.insert(model.clone());
                }
                result.numbers.insert(model.clone(), number);
                result.boxes.entry(model.clone()).or_insert(made.bounds);
            }
            if copied + rebuilt > 0 {
                let (head, data) = target.binder.write()?;
                let back = Bxf4::read_with(&head, &data, &self.output.options)?;
                if back.files.len() != target.binder.files.len() {
                    return Err(AppError::invalid(format!("Collision file count changed in {header}.")));
                }
                write(&header, head, data, &back.files)?;
            }
            result.notes.push(format!("{header}: {copied} copied and {rebuilt} rebuilt."));
        }
        for ((from, to), count) in remapped {
            result.notes.push(format!("Mapped surface {from} to {to} on {count} triangles."));
        }
        for model in models.difference(&built) {
            result.warnings.push(format!("No usable collision for {model}. Omitted its part."));
        }
        result.numbers.retain(|k, _| built.contains(k));
        Ok(result)
    }
}

fn taken(naming: Naming, map: &str, number: &str, occupied: &BTreeSet<String>) -> bool {
    ["l", "h"]
        .into_iter()
        .any(|layer| naming.file_name(layer, map, number).is_ok_and(|name| occupied.contains(&name.to_lowercase())))
}

#[cfg(test)]
#[test]
fn repeat_collision_install_checks_the_member_in_its_own_layer() {
    let mut target = Target {
        binder: Bxf4 { files: vec![BinderFile::default()], ..Default::default() },
        sample: 0,
        folder: "map".into(),
        compression: DcxType::None,
        template: HavokDocument::read(
            include_bytes!("../../../../sb-collision/tests/fixtures/shapes/er_new.hkx"),
            profile(ProjectType::ER).unwrap(),
            None,
        )
        .unwrap(),
        existing: BTreeMap::new(),
    };
    let name = "h000001.hkx.dcx";
    let high = "/map/high.hkxbhd";
    let low = "/map/low.hkxbhd";
    let mut manifest = Manifest::default();
    target.install(&mut manifest, high, name.into(), vec![1]).unwrap();
    let id = target.binder.files[1].id;
    target.binder.files[0].bytes.push(55);
    let other = target.binder.files[0].clone();
    let err = target.install(&mut manifest, low, name.into(), vec![2]).unwrap_err();
    assert_eq!(err.code, sb_contract::ErrorCode::Conflict);
    target.install(&mut manifest, high, name.into(), vec![2]).unwrap();
    assert_eq!(target.binder.files[0], other);
    assert_eq!(target.binder.files[1].id, id);
    assert_eq!(target.binder.files[1].bytes, [2]);
    target.binder.files[1].bytes.push(3);
    let err = target.install(&mut manifest, high, name.into(), vec![4]).unwrap_err();
    assert_eq!(err.code, sb_contract::ErrorCode::Conflict);
    assert_eq!(target.binder.files[1].bytes, [2, 3]);
    target.existing.insert(name.into(), None);
    assert!(target.install(&mut manifest, high, name.into(), vec![2, 3]).is_err());
}

#[cfg(test)]
#[test]
fn a_number_used_only_by_the_other_layer_is_reserved() {
    let map = "m10_00_00_00";
    let naming = Naming::new(containers_game(ProjectType::ER).unwrap());
    for layer in ["l", "h"] {
        let occupied = BTreeSet::from([naming.file_name(layer, map, "000123").unwrap().to_lowercase()]);
        let mut manifest = Manifest::default();
        let first =
            manifest.model_number(map, "m11_00_00_00", "h000123", |n| taken(naming, map, n, &occupied)).unwrap();
        assert_eq!(first, "900000");
        assert_eq!(manifest.model_number(map, "m11_00_00_00", "h000123", |_| true).unwrap(), first);
    }
}
