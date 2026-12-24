use ed_param::bank::ParamBanks;
use sb_contract::{Project, Result};
use sb_fields::{FieldDesc, FieldType, Object, TypeDesc, Value};
use sb_io::{Matrix4x4, Quaternion, Vector2, Vector3};
use sb_mapfiles::mpw::Panel;
use sb_msb::Shape;

use super::fields::own_field;
use super::per_type::PerType;
use super::transform::{self, to_radians};
use super::{rows, Transform};
use crate::session::{EntityData, EntityKind, OpenMap};

/// How deep a wall that multiplayer puts up is shown. The file only says where it is.
const WALL_DEPTH: f32 = 0.2;
const LIMIT_DEPTH: f32 = 1.0;
/// Something with a scale of 0 couldn't be seen or picked.
const SMALLEST: f32 = 0.1;

/// Where the objects of a map are. It only reads: a transform is worked out each time from the fields.
///
/// The params are for the objects of Dark Souls II, whose places are in rows. Without them those are at the origin.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    pub(super) map: &'a OpenMap,
    pub(super) params: Option<&'a ParamBanks>,
}

/// The fields that place an object of a type, by index.
#[derive(Debug, Clone, Copy)]
pub(super) struct Layout {
    pub position: Option<usize>,
    pub rotation: Option<Rotation>,
    /// Only around Y, in degrees (`RotationY`).
    yaw: Option<usize>,
    pub scale: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Rotation {
    pub index: usize,
    /// `[RotationRadians]`. Others are in degrees.
    pub radians: bool,
    /// `[RotationXZY]`
    pub xzy: bool,
}

static LAYOUTS: PerType<Layout> = PerType::new(Layout::new);

impl Layout {
    pub fn of(object: &dyn Object) -> Self {
        LAYOUTS.of(&object.object_type())
    }

    fn new(ty: &TypeDesc) -> Self {
        let find = |name, wanted: &FieldType| own_field(ty, name).filter(|index| ty.fields[*index].ty == *wanted);
        let vector = |name| find(name, &FieldType::Vector3);
        let rotation = |index: usize| {
            let has = |attribute| FieldDesc::attribute(&ty.fields[index], attribute).is_some();
            Rotation { index, radians: has("RotationRadians"), xzy: has("RotationXZY") }
        };
        Self {
            position: vector("Position"),
            rotation: vector("Rotation").map(rotation),
            yaw: find("RotationY", &FieldType::F32),
            scale: vector("Scale"),
        }
    }

    fn transform(&self, object: &dyn Object) -> Transform {
        let vector = |index: usize| vector_at(object, index);
        let rotation = match (self.rotation, self.yaw) {
            (Some(rotation), _) => rotation.read(vector(rotation.index)),
            (None, Some(yaw)) => {
                let yaw = match object.get_at(yaw) {
                    Some(Value::F32(yaw)) => yaw,
                    _ => 0.0,
                };
                transform::from_euler(Vector3::new(0.0, to_radians(yaw), 0.0))
            }
            (None, None) => Quaternion::IDENTITY,
        };
        Transform {
            position: self.position.map(vector).unwrap_or_default(),
            rotation,
            scale: self.scale.map_or(Vector3::ONE, vector),
        }
    }
}

/// Where an object is by its own fields, also before it is in a map.
pub(crate) fn own_transform(object: &dyn Object) -> Transform {
    visible(Layout::of(object).transform(object))
}

impl Rotation {
    fn read(self, angles: Vector3) -> Quaternion {
        let angles = match self.radians {
            true => angles,
            false => Vector3::new(to_radians(angles.x), to_radians(angles.y), to_radians(angles.z)),
        };
        match self.xzy {
            true => transform::from_euler_xzy(angles),
            false => transform::from_euler(angles),
        }
    }

    /// The value for the field.
    pub fn write(self, transform: &Transform) -> Vector3 {
        let angles = if self.xzy { transform.euler_xzy() } else { transform.euler() };
        match self.radians {
            true => angles,
            false => angles * transform::DEGREES,
        }
    }
}

pub(super) fn vector_at(object: &dyn Object, index: usize) -> Vector3 {
    match object.get_at(index) {
        Some(Value::Vector3(vector)) => vector,
        _ => Vector3::ZERO,
    }
}

/// The scale that makes the shape of size 1 as large as this one. `None` for those without a size.
fn size_of(shape: &Shape) -> Option<Vector3> {
    match *shape {
        Shape::Box { width, depth, height } => Some(Vector3::new(width, height, depth)),
        Shape::Sphere { radius } => Some(Vector3::splat(radius)),
        Shape::Cylinder { radius, height } => Some(Vector3::new(radius, height, radius)),
        Shape::Rectangle { width, depth } => Some(Vector3::new(width, 0.0, depth)),
        Shape::Circle { radius } => Some(Vector3::new(radius, 0.0, radius)),
        Shape::Point {} | Shape::Composite { .. } => None,
    }
}

/// An edge of a map limit, which is placed by its ends (`MSLD.Edge`).
#[derive(Debug, Clone, Copy)]
pub(super) struct LimitEdge {
    pub start: Vector3,
    pub end: Vector3,
    height: f32,
}

impl LimitEdge {
    pub fn read(edge: &dyn Object) -> Option<Self> {
        let ty = edge.object_type();
        let value = |name| edge.get_at(ty.position(name)?);
        match (value("Start")?, value("End")?, value("Height")?) {
            (Value::Vector3(start), Value::Vector3(end), Value::F32(height)) => Some(Self { start, end, height }),
            _ => None,
        }
    }

    /// Which way it runs. Whether an end is higher doesn't matter, as the walls are upright.
    pub fn yaw(&self) -> f32 {
        let along = self.end - self.start;
        (-along.z).atan2(along.x)
    }

    /// Of a box that stands on the middle of the edge and is as long and as high as the wall.
    pub fn transform(&self) -> Transform {
        let along = self.end - self.start;
        Transform {
            position: (self.start + self.end) / 2.0,
            rotation: Quaternion::from_axis_angle(Vector3::UNIT_Y, self.yaw()),
            scale: Vector3::new(Vector2::new(along.x, along.z).length(), self.height, LIMIT_DEPTH),
        }
    }
}

impl<'a> Places<'a> {
    pub fn new(map: &'a OpenMap, params: Option<&'a ParamBanks>) -> Self {
        Self { map, params }
    }

    /// With the params of the project, if they are loaded.
    pub fn of(project: &'a Project, map: &'a OpenMap) -> Self {
        Self::new(map, project.parts.get::<ParamBanks>().ok())
    }

    /// Where an object is, relative to its parent (`GetLocalTransform`). The scale of a region is the size of its
    /// shape.
    pub fn local_transform(&self, id: u32) -> Result<Transform> {
        let entity = self.map.entity(id)?;
        let kind = entity.kind();
        if let EntityData::Rows { row, location } = entity.data() {
            return Ok(visible(self.row_transform(kind, *row, *location)));
        }
        let Some(object) = self.map.fields(id) else { return Ok(Transform::default()) };
        if kind == EntityKind::MapLimitEdge {
            if let Some(edge) = LimitEdge::read(object) {
                let mut transform = edge.transform();
                for scale in [&mut transform.scale.x, &mut transform.scale.y] {
                    if *scale == 0.0 {
                        *scale = SMALLEST;
                    }
                }
                return Ok(transform);
            }
        }
        let mut transform = Layout::of(object).transform(object);
        let size = match kind {
            EntityKind::Region => entity.entry().and_then(|entry| entry.shape()).and_then(size_of),
            EntityKind::MultiPlayerWall => Some(Vector3::new(Panel::WIDTH, Panel::HEIGHT, WALL_DEPTH)),
            _ => None,
        };
        transform.scale = size.unwrap_or(transform.scale);
        Ok(visible(transform))
    }

    fn row_transform(&self, kind: EntityKind, row: u32, location: Option<u32>) -> Transform {
        let read = |column: &str| match rows::value(self.params?, row, location, column)? {
            sb_params::Value::F32(value) => Some(value),
            _ => None,
        };
        let vector = |names: [&str; 3], default: f32| {
            let [x, y, z] = names.map(|name| read(name).unwrap_or(default));
            Vector3::new(x, y, z)
        };
        let angles = rows::ROTATION.map(read);
        let rotation = match angles {
            [None, None, None] => Quaternion::IDENTITY,
            [None, Some(y), _] => transform::from_euler(Vector3::new(0.0, to_radians(y), 0.0)),
            [x, y, z] => {
                let turned = y.map_or(0.0, |y| y + rows::TURN);
                let angles = [x.unwrap_or(0.0), turned, z.unwrap_or(0.0)].map(to_radians);
                transform::from_euler(Vector3::new(angles[0], angles[1], angles[2]))
            }
        };
        let scale = match kind {
            EntityKind::DS2EventLocation => vector(rows::SCALE, 1.0),
            _ => Vector3::ONE,
        };
        Transform { position: vector(rows::POSITION, 0.0), rotation, scale }
    }

    /// The parents of an object, from the nearest on.
    fn parents(&self, id: u32) -> Result<impl Iterator<Item = u32> + 'a> {
        let map = self.map;
        let parent = move |id: u32| map.entity(id).ok()?.parent();
        Ok(std::iter::successors(map.entity(id)?.parent(), move |id| parent(*id)))
    }

    /// The product of a matrix with those of the parents that are placed.
    fn below_parents(&self, id: u32, mut matrix: Matrix4x4) -> Result<Matrix4x4> {
        for parent in self.parents(id)? {
            if self.map.entity(parent)?.kind().has_transform() {
                matrix = matrix * self.local_transform(parent)?.matrix();
            }
        }
        Ok(matrix)
    }

    /// Where an object is in the world, as it is drawn.
    pub fn world_matrix(&self, id: u32) -> Result<Matrix4x4> {
        self.below_parents(id, self.local_transform(id)?.matrix())
    }

    /// What the transform of an object is relative to: the world matrix of its parents (`MapPlacement.GetParentWorld`).
    pub fn parent_world(&self, id: u32) -> Result<Matrix4x4> {
        self.below_parents(id, Matrix4x4::IDENTITY)
    }

    /// The positions and angles of all parents added up, which the gizmo works with. It only is where they are when at
    /// most one of them is turned.
    pub fn root_transform(&self, id: u32) -> Result<Transform> {
        self.parents(id)?.try_fold(Transform::default(), |sum, parent| Ok(sum.plus(&self.local_transform(parent)?)))
    }

    /// The transform of an object below that of its parents, by [`root_transform`](Self::root_transform)
    /// (`GetRootLocalTransform`).
    pub fn root_local_transform(&self, id: u32) -> Result<Transform> {
        let mut transform = self.local_transform(id)?;
        if id != self.map.root() {
            let root = self.root_transform(id)?;
            transform.rotation = transform.rotation * root.rotation;
            transform.position = transform.position.rotate(root.rotation) + root.position;
        }
        Ok(transform)
    }

    /// Where an object goes when the gizmo is dragged from one transform to another.
    pub fn project_gizmo_delta(&self, id: u32, original: &Transform, current: &Transform) -> Result<Transform> {
        let local = self.local_transform(id)?;
        let root = self.root_transform(id)?;
        let turn = current.rotation * original.rotation.inverse();
        let moved = (current.position - original.position).rotate(root.rotation.inverse());
        // The center that objects are turned around is off by the place of the map
        let offset = root.position.rotate(root.rotation);
        let from_center = local.position - original.position + offset;
        let from_center = from_center.rotate(original.rotation.conjugate()).rotate(current.rotation);
        Ok(Transform {
            position: original.position + from_center + (moved - offset),
            rotation: turn * local.rotation,
            scale: local.scale * (current.scale / original.scale),
        })
    }
}

fn visible(mut transform: Transform) -> Transform {
    if transform.scale == Vector3::ZERO {
        transform.scale = Vector3::splat(SMALLEST);
    }
    transform
}
