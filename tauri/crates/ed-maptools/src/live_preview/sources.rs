//! The model row and first relative ID use the same rules as the
//! inspector. A dummy belongs to the reference pose, not the current clip.
use super::*;
use ed_map::{
    entities::{Places, Role},
    page,
    param_links::sfx,
    session::{EntityKind, MapSession, OpenMap},
};
use sb_fields::Value;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_project::{
    locators::models,
    project_model::{containers_game, read_options},
};
use sb_resources::animation_data::ModelRig;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug)]
struct Candidate {
    id: u32,
    name: String,
    model: Option<String>,
    row: Option<i32>,
    slot: sfx::Slot,
    world: Matrix4x4,
    distance: f32,
}

#[derive(Clone, PartialEq)]
pub(super) struct Options {
    sfx: bool,
    wind: bool,
    message: bool,
    pub assets: bool,
    selected: bool,
    distance: f32,
    limit: usize,
}

impl Options {
    pub fn of(settings: &Settings, game: ProjectType) -> Self {
        let c = &settings.map_editor;
        Self {
            sfx: c.MapEditor_Effects_Sfx,
            wind: c.MapEditor_Effects_WindSfx,
            message: c.MapEditor_Effects_MessageSfx,
            assets: c.MapEditor_Effects_Assets && sfx::table(game).is_some(),
            selected: c.MapEditor_Effects_Selected_Only,
            distance: c.MapEditor_Effects_Max_Distance.clamp(0., 5000.),
            limit: c.MapEditor_Effects_Max_Count.clamp(0, 256) as usize,
        }
    }
    fn region(&self, kind: &str) -> Option<&'static str> {
        match kind {
            "SFX" if self.sfx => Some("EffectID"),
            "WindSFX" if self.wind => Some("EffectID"),
            "Message" if self.message => Some("MessageSfxID"),
            _ => None,
        }
    }
    fn in_range(&self, distance: f32) -> bool {
        distance.is_finite() && (self.selected || distance <= self.distance * self.distance)
    }
}

fn region(map: &OpenMap, id: u32, property: &str) -> Option<sfx::Slot> {
    let effect = i32::try_from(sb_fields::get(map.fields(id)?, property).ok()?.as_integer()?).ok()?;
    (effect > 0).then_some(sfx::Slot { effect, dummy: -1, slot: 0 })
}

fn without_scale(world: Matrix4x4) -> Matrix4x4 {
    let d = world.decompose();
    Matrix4x4::from_quaternion(d.rotation.unwrap_or(Quaternion::IDENTITY)) * Matrix4x4::from_translation(d.translation)
}

fn seed(id: i32, name: &str, slot: u8) -> u32 {
    // Stable across rescans and runs, unlike the randomized .NET string hash.
    let mut hash = (id as u32).wrapping_mul(16777619);
    for b in name.bytes().chain([slot]) {
        hash = (hash ^ u32::from(b)).wrapping_mul(16777619);
    }
    hash | 1
}

pub(super) struct Found {
    candidates: Vec<Candidate>,
    project: ProjectModel,
    pub options: Options,
}

pub(super) fn scan(p: &Project, view: u32, eye: Vector3, options: Options) -> Result<Found> {
    let project = p.parts.get::<ProjectModel>()?;
    let game = project.descriptor.project_type;
    let selected = p.parts.get::<MapViews>()?.get(view)?.objects().iter().copied().collect::<HashSet<_>>();
    let mut candidates = vec![];
    let mut rows = BTreeMap::new();
    for map in p.parts.get::<MapSession>()?.maps().iter().filter(|map| map.view() == view) {
        let places = Places::of(p, map);
        for (id, kind, entry) in map.entries() {
            if (options.selected && !selected.contains(&id)) || page::is_hidden(p, id) {
                continue;
            }
            if kind == EntityKind::Region {
                let Some(slot) = options.region(entry.kind().name).and_then(|key| region(map, id, key)) else {
                    continue;
                };
                let world = places.world_matrix(id)?;
                let distance = world.translation().distance_squared(eye);
                if distance.is_finite() {
                    candidates.push(Candidate {
                        id,
                        name: entry.name().into(),
                        model: None,
                        row: None,
                        slot,
                        world,
                        distance,
                    });
                }
            } else if options.assets && kind == EntityKind::Part && Role::of(entry) == Some(Role::Asset) {
                let Some(relative) = sfx::relative(map, id).filter(|r| *r >= 0) else { continue };
                let Some(Value::String(model)) = map.value(id, "ModelName").ok() else { continue };
                let Some(row) = sfx::row(game, &model, relative) else { continue };
                let world = places.world_matrix(id)?;
                let distance = world.translation().distance_squared(eye);
                if !options.in_range(distance) {
                    continue;
                }
                let slots = rows.entry(row).or_insert_with(|| sfx::effects(p, game, row).unwrap_or_default());
                for &slot in slots.iter() {
                    candidates.push(Candidate {
                        id,
                        name: entry.name().into(),
                        model: Some(model.clone()),
                        row: Some(row),
                        slot,
                        world,
                        distance,
                    });
                }
            }
        }
    }
    candidates.sort_by(|a, b| {
        a.distance.total_cmp(&b.distance).then_with(|| a.name.cmp(&b.name)).then(a.slot.slot.cmp(&b.slot.slot))
    });
    Ok(Found { candidates, project: project.clone(), options })
}

pub(super) type Rigs = HashMap<String, Option<Arc<ModelRig>>>;

fn read(project: &ProjectModel, settings: &Settings, name: &str) -> Result<Option<Arc<ModelRig>>> {
    let Some(path) = models::object(project, name).container(project) else { return Ok(None) };
    let Some(bytes) = project.files.fs().try_read(&path)? else { return Ok(None) };
    let game = project.descriptor.project_type;
    let options = read_options(containers_game(game)?, settings);
    Ok(ModelRig::read(game, bytes.to_vec(), name, &options)?.map(Arc::new))
}

fn dummy(rig: &ModelRig, id: i32) -> Matrix4x4 {
    let Some(d) = (id >= 0).then(|| rig.find_dummy(id)).flatten() else {
        return Matrix4x4::IDENTITY;
    };
    d.node.and_then(|index| rig.nodes().get(index)).map_or(d.offset, |node| d.offset * node.reference_world)
}

#[derive(Default)]
pub(super) struct Active {
    pub emitters: Vec<Emitter>,
    pub rows: Vec<Info>,
    pub total: usize,
    pub unreadable: usize,
}

impl Found {
    pub fn prepare(&self, cx: &TaskContext, rigs: &mut Rigs) -> Result<Active> {
        let settings = cx.shared().get::<Settings>();
        let mut active = Active::default();
        let mut missing = HashSet::new();
        for candidate in &self.candidates {
            cx.check()?;
            let s = candidate.slot;
            let world = if let Some(name) = &candidate.model {
                let key = name.to_ascii_lowercase();
                let rig = rigs.entry(key).or_insert_with(|| match read(&self.project, &settings, name) {
                    Ok(rig) => rig,
                    Err(e) => {
                        tracing::warn!("Could not read effect attachments for {name}: {e}");
                        None
                    }
                });
                let Some(rig) = rig.as_ref() else {
                    missing.insert(name);
                    continue;
                };
                dummy(rig, s.dummy) * candidate.world
            } else {
                candidate.world
            };
            active.total += 1;
            if active.emitters.len() >= self.options.limit || !self.options.in_range(candidate.distance) {
                continue;
            }
            active.emitters.push(Emitter {
                object: candidate.id,
                slot: s.slot,
                effect: s.effect,
                seed: seed(s.effect, &candidate.name, s.slot),
                world: without_scale(world),
            });
            active.rows.push(Info {
                object: candidate.id,
                name: candidate.name.clone(),
                slot: s.slot,
                effect: s.effect,
                row: candidate.row,
                dummy: s.dummy,
            });
        }
        active.unreadable = missing.len();
        Ok(active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_ignores_range_and_each_source_switch_is_independent() {
        let mut options = Options::of(&Settings::default(), ProjectType::ER);
        options.sfx = true;
        options.wind = false;
        options.message = true;
        assert_eq!(options.region("Message"), Some("MessageSfxID"));
        assert_eq!(options.region("WindSFX"), None);
        assert_eq!(options.region("SFX"), Some("EffectID"));
        assert_eq!(options.region("Weather"), None);
        options.distance = 2.;
        options.selected = false;
        assert!(options.in_range(4.));
        assert!(!options.in_range(5.));
        options.selected = true;
        assert!(options.in_range(100_000.));
        assert!(!options.in_range(f32::NAN));
    }

    #[test]
    fn translation_and_rotation_remain_when_the_model_is_scaled() {
        let base = Matrix4x4::from_translation(Vector3::new(12., -4., 7.));
        assert_eq!(without_scale(Matrix4x4::from_scale(Vector3::new(1., 2., 3.)) * base), base);
        assert_ne!(seed(7, "test", 0), seed(7, "test", 3));
    }
}
