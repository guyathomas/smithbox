//! Extract placements from each source MSB, including DB_NT's instanced
//! prefabs. Model keys are case-insensitive across platforms.
use super::super::{game::Game, stage::Stage};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_maps::read::MapFile;
use sb_viewport::Transform;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub model: String,
    pub position: Vector3,
    pub rotation: Vector3,
    pub scale: Vector3,
    pub hit: u8,
}
impl Part {
    pub fn matrix(&self) -> Matrix4x4 {
        let mut t = Transform::from_euler(self.position, self.rotation * std::f32::consts::PI / 180.);
        t.scale = self.scale;
        t.world_matrix()
    }
    fn member(&self, member: &Part) -> Self {
        let world = member.matrix() * self.matrix();
        let parts = world.decompose();
        let (rotation, scale) = match parts.rotation {
            Some(q) => {
                let t = Transform::new(parts.translation, q.normalize(), parts.scale);
                (t.euler() * 180. / std::f32::consts::PI, parts.scale)
            }
            None => (Vector3::ZERO, Vector3::ONE),
        };
        Self {
            name: format!("{}/{}", self.name, member.name),
            model: member.model.clone(),
            position: parts.translation,
            rotation,
            scale,
            hit: 8,
        }
    }
}
#[derive(Default)]
pub struct Source {
    pub pieces: Vec<Part>,
    pub collisions: Vec<Part>,
    pub assets: Vec<Part>,
    prefabs: Vec<Part>,
}

pub fn models(parts: &[Part]) -> BTreeSet<String> {
    parts.iter().map(|p| p.model.to_ascii_lowercase()).collect()
}

impl Source {
    /// The manifest keys and ordering ignore case, but PortAssetsNr uses the
    /// first MSB spelling for the generated param row name.
    pub fn asset_models(&self) -> Vec<&str> {
        let mut names = BTreeMap::new();
        for part in &self.assets {
            names.entry(part.model.to_ascii_lowercase()).or_insert(part.model.as_str());
        }
        names.into_values().collect()
    }

    fn from_map(map: &MapFile) -> Result<Self> {
        let mut source = Self::default();
        macro_rules! read {
            ($game:ident, $msb:expr,$object:ident $(,$prefab:ident)?) => {{
                use sb_msb::$game::parts::PartData;
                for p in &$msb.parts.entries {
                    let Some(model)=&p.model_name else {continue};
                    let mut part=Part{
                        name:p.name.clone(),model:model.clone(),position:p.position,rotation:p.rotation,scale:p.scale,hit:8
                    };
                    match &p.data {
                        PartData::MapPiece(_)=>source.pieces.push(part),
                        PartData::Collision(c)=>{part.hit=c.hit_filter_id;source.collisions.push(part)},
                        PartData::$object(_)=>source.assets.push(part),
                        $(PartData::$prefab(_)=>source.prefabs.push(part),)?
                        _=>(),
                    }
                }
            }};
        }
        match map {
            MapFile::DS1(m) => read!(ds1, m, Object),
            MapFile::BB(m) => read!(bb, m, Object),
            MapFile::DS3(m) => read!(ds3, m, Object),
            MapFile::SDT(m) => read!(sdt, m, Object),
            MapFile::ER(m) => read!(er, m, Asset),
            MapFile::NR(m) => read!(nr, m, Asset),
            MapFile::DB_NT(m) => read!(db_nt, m, Asset, PrefabAsset),
            _ => return Err(AppError::unsupported("The source game is not supported by Map Port.")),
        }
        Ok(source)
    }

    pub fn read(cx: &TaskContext, game: &Game, id: &str, stage: &mut Stage) -> Result<Self> {
        let map = MapFile::read(game.kind, &game.read(&game.msb_path(id))?, &game.options)?;
        let mut source = Self::from_map(&map)?;
        stage.notes.push(format!(
            "{} {id}: {} map pieces, {} collisions, {} objects or assets.",
            game.kind,
            source.pieces.len(),
            source.collisions.len(),
            source.assets.len()
        ));
        if game.kind == ProjectType::SDT && !source.assets.is_empty() {
            stage.notes.push(format!("{} Sekiro objects omitted.", source.assets.len()));
            source.assets.clear();
        }
        if !source.prefabs.is_empty() {
            let mut cache = BTreeMap::new();
            let before = source.assets.len();
            for prefab in &source.prefabs {
                cx.check()?;
                let key = prefab.model.to_ascii_lowercase();
                if !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                    return Err(AppError::invalid("Invalid prefab model name."));
                }
                if !cache.contains_key(&key) {
                    let path = format!("/asset/aep/mapstudio/{key}_000.msb.dcx");
                    let members = match game.optional(&path)? {
                        Some(bytes) => Self::from_map(&MapFile::read(game.kind, &bytes, &game.options)?)?.assets,
                        None => {
                            stage.warnings.push(format!("Missing prefab {key}, skipped its members."));
                            Vec::new()
                        }
                    };
                    cache.insert(key.clone(), members);
                }
                source.assets.extend(cache[&key].iter().map(|member| prefab.member(member)));
            }
            stage.notes.push(format!(
                "{} prefabs expanded to {} assets.",
                source.prefabs.len(),
                source.assets.len() - before
            ));
        }
        Ok(source)
    }
}

#[cfg(test)]
#[test]
fn a_prefab_applies_local_then_parent_and_keeps_member_rotation() {
    let parent = Part {
        name: "prefab".into(),
        model: "aep01".into(),
        position: Vector3::new(10., 20., 30.),
        rotation: Vector3::new(0., 90., 0.),
        scale: Vector3::splat(2.),
        hit: 8,
    };
    let member = Part {
        name: "pot".into(),
        model: "AEG123_456".into(),
        position: Vector3::UNIT_X,
        rotation: Vector3::new(11., 17., 31.),
        scale: Vector3::ONE,
        hit: 8,
    };
    let made = parent.member(&member);
    assert_eq!(made.name, "prefab/pot");
    assert_eq!(made.model, member.model);
    for p in [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z] {
        assert!((p.transform(&made.matrix()) - p.transform(&(member.matrix() * parent.matrix()))).length() < 0.0001);
    }
}
