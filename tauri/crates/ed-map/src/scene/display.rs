//! Storage layouts and loader choices, including MSBE's separate condition bit.
//! NewGroups does the reverse split when an action writes the array.
use crate::{
    actions::NewGroups,
    entities::{find_field, Role},
    session::OpenMap,
};
use sb_contract::ProjectType;
use sb_fields::{FieldPath, Object, Step, Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum Mode {
    #[default]
    Stored,
    Merged,
    Replaced,
    NoAlternate,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum EditSet {
    #[default]
    Main,
    Alternate,
    AlternateMask,
    StandingDraw,
    Backread,
    Navmesh,
    ConnectTarget,
}

pub fn width(game: ProjectType) -> usize {
    match game {
        ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R | ProjectType::DS2 | ProjectType::DS2S => 4,
        _ => 8,
    }
}

pub fn loader_modes(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB)
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: &'static str,
    pub path: FieldPath,
    pub words: Vec<u32>,
}
impl Field {
    pub fn change(&self, object: u32, groups: Vec<u32>) -> Option<NewGroups> {
        // Several on-disk representations of the same logical mask are possible
        // when a Condition is stored separately. Preserve the original on a no-op.
        (self.words != groups).then(|| NewGroups { object, path: self.path.clone(), groups })
    }
    pub fn alternate(&self) -> Option<(&'static str, &'static str)> {
        match self.name {
            "DisplayGroups" => Some(("AltDisplayGroups", "AltDisplayGroupsMask")),
            "DrawGroups" => Some(("AltDrawGroups", "AltDrawGroupsMask")),
            _ => None,
        }
    }
}

pub type Pair = [Option<Field>; 2];

pub struct Loaded {
    pub draw: Vec<u32>,
    pub display: Vec<u32>,
    pub zero_hidden: bool,
    pub modern: bool,
}
impl Loaded {
    pub fn ground(&self) -> &[u32] {
        if self.modern && self.display.iter().all(|&v| v == 0) {
            &self.draw
        } else {
            &self.display
        }
    }
}

pub struct Part<'a> {
    pub object: &'a dyn Object,
    pub role: Option<Role>,
}

const STRUCT: &str = "DisplayGroupStruct";

impl<'a> Part<'a> {
    pub fn get(map: &'a OpenMap, id: u32) -> Option<Self> {
        Some(Self { object: map.fields(id)?, role: map.entity(id).ok()?.role() })
    }
    pub fn value(&self, name: &str) -> Option<Value> {
        find_field(self.object, name)?.get(self.object).ok()
    }
    pub fn has(&self, name: &str) -> bool {
        find_field(self.object, name).is_some()
    }
    pub fn modern(&self) -> bool {
        self.role != Some(Role::ConnectCollision) && self.has("AltDisplayGroups")
    }
    pub fn legacy(&self) -> bool {
        self.has("DrawGroups")
            && self.has("DispGroups")
            && !self.has("AltDisplayGroups")
            && !self.has(STRUCT)
            && !self.object.object_type().name.starts_with("SoulsFormats.MSB2+")
    }
    pub fn array(&self, name: &'static str) -> Option<Field> {
        let path = find_field(self.object, name)?;
        let (values, condition) = if name == STRUCT {
            let child = |field: &str| path.child(Step::Field(field.into())).get(self.object).ok();
            (
                child("DispGroups")?,
                child("Condition").and_then(|v| v.as_integer()).and_then(|n| usize::try_from(n).ok()),
            )
        } else {
            (path.get(self.object).ok()?, None)
        };
        let Value::Array(values) = values else { return None };
        let mut words: Vec<_> = values
            .into_iter()
            .map(|v| match v {
                Value::I32(i) => Some(i as u32),
                Value::U32(u) => Some(u),
                _ => None,
            })
            .collect::<Option<_>>()?;
        if let Some(bit) = condition {
            if let Some(w) = words.get_mut(bit / 32) {
                *w |= 1 << (bit % 32);
            }
        }
        Some(Field { name, path, words })
    }
    fn shown(&self) -> Option<Field> {
        self.array("DisplayGroups").or_else(|| self.array("DispGroups"))
    }
    pub fn connect(&self) -> Option<Field> {
        if self.role != Some(Role::ConnectCollision) {
            return None;
        }
        if self.has(STRUCT) {
            self.array(STRUCT)
        } else if self.legacy() {
            self.shown()
        } else {
            None
        }
    }
    pub fn pair(&self, set: EditSet) -> Pair {
        let a = |name| self.array(name);
        match set {
            EditSet::Main if self.modern() => {
                [self.shown(), if self.role == Some(Role::Collision) { a(STRUCT) } else { None }]
            }
            EditSet::Main => [a("DrawGroups"), self.shown()],
            EditSet::Alternate => [a("AltDrawGroups"), a("AltDisplayGroups")],
            EditSet::AlternateMask => [a("AltDrawGroupsMask"), a("AltDisplayGroupsMask")],
            EditSet::StandingDraw => [a("DrawGroups"), None],
            EditSet::Backread => [a("BackreadGroups"), None],
            EditSet::Navmesh => [a("NvmGroups"), None],
            EditSet::ConnectTarget => [self.connect(), None],
        }
    }
    pub fn uses_alternate(&self) -> bool {
        matches!(self.value("UseAltGroups"),Some(Value::U8(n)) if n!=0)
    }
    fn load(&self, field: &Field, mode: Mode) -> Vec<u32> {
        let mut words = field.words.clone();
        let Some((alt, mask)) = field.alternate() else { return words };
        let Some(other) = self.array(alt) else { return words };
        match mode {
            Mode::Replaced if field.name == "DisplayGroups" => {
                for (w, v) in words.iter_mut().zip(other.words) {
                    *w = v;
                }
            }
            Mode::Merged if !matches!(self.value("NoAltGroupMerge"),Some(Value::U8(n)) if n!=0) => {
                if let Some(keep) = self.array(mask) {
                    for ((w, v), m) in words.iter_mut().zip(other.words).zip(keep.words) {
                        *w = (*w & m) | (v & !m);
                    }
                }
            }
            _ => (),
        }
        words
    }
    /// The map display board adjusts the draw groups. In a cutscene this
    /// rule also applies to the display groups of the collision below the camera.
    pub fn collision_zero_rule(&self, words: &mut [u32]) {
        if self.role == Some(Role::Collision) && self.legacy() {
            let filter = match self.value("HitFilterID") {
                Some(Value::U8(id)) => Some(id),
                _ => None,
            };
            super::groups::legacy_collision(words, filter);
        }
    }
    pub fn resolve(&self, pair: &Pair, mode: Mode) -> Option<Loaded> {
        let first = pair[0].as_ref()?;
        let loader = mode != Mode::Stored
            && matches!(self.role, Some(Role::MapPiece | Role::Collision | Role::Asset))
            && matches!(self.value("UseAltGroups"), Some(Value::U8(_)));
        let load =
            |field: &Field| if loader && self.uses_alternate() { self.load(field, mode) } else { field.words.clone() };
        let mut draw = load(first);
        let display = pair[1].as_ref().map_or_else(|| vec![0; draw.len()], load);
        if self.role == Some(Role::Collision) {
            if loader && first.name == "DrawGroups" {
                for (d, m) in draw.iter_mut().zip(&display) {
                    *d |= m;
                }
            }
            self.collision_zero_rule(&mut draw);
        }
        Some(Loaded {
            draw,
            display,
            modern: self.modern(),
            zero_hidden: loader && matches!(mode, Mode::Replaced | Mode::NoAlternate),
        })
    }
}
