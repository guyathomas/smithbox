//! What the nodes of an FBX 7 file mean: models with their parents and properties, takes with their curves, axes,
//! units, frame rate and bind pose.

mod curve;
mod evaluate;
mod properties;
mod read;

use crate::dotnet;
use indexmap::IndexMap;
use sb_io::{Matrix4x4, Vector3, Vector4};
use std::collections::HashMap;
use std::sync::Arc;

pub use curve::{FbxCurve, FbxKey};
pub(crate) use evaluate::Channel;
pub use properties::{FbxProperties, FbxPropertyValue};

#[derive(Debug, Clone, Default)]
pub struct FbxScene {
    pub version: i32,
    pub creator: String,
    pub comment: String,
    pub axes: FbxAxes,
    /// Centimetres per unit of the file.
    pub unit_scale_factor: f64,
    pub frame_rate: f64,
    /// By id, in the file's order.
    pub models: IndexMap<i64, FbxModel>,
    pub stacks: Vec<FbxAnimationStack>,
    /// World matrices of the bind pose by the id of the model.
    pub bind_pose: HashMap<i64, Matrix4x4>,
    /// How many models don't have FBX's usual inheritance of transforms, RSrs. They are read as if they did.
    pub other_inherit_types: usize,
    curve_nodes: Vec<CurveNode>,
    curves: IndexMap<i64, FbxCurve>,
    /// Indices of all models, parents before their children.
    pub(crate) parents_first: Vec<usize>,
}

/// Which axes of the file are up, front and across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FbxAxes {
    pub up: FbxAxis,
    pub front: FbxAxis,
    pub coord: FbxAxis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FbxAxis {
    /// X, Y or Z as 0, 1 or 2. A damaged file may have others.
    pub axis: i32,
    /// Negative if the axis points the other way.
    pub sign: i32,
}

/// Y up, Z front, X across.
impl Default for FbxAxes {
    fn default() -> Self {
        let axis = |axis| FbxAxis { axis, sign: 1 };
        Self { up: axis(1), front: axis(2), coord: axis(0) }
    }
}

impl FbxAxis {
    fn is_negative(self) -> bool {
        self.sign < 0
    }

    fn name(self) -> String {
        let sign = if self.is_negative() { '-' } else { '+' };
        format!("{sign}{}", ['X', 'Y', 'Z'][self.axis.clamp(0, 2) as usize])
    }
}

/// A model (a joint, a mesh or a node without either) with its properties.
#[derive(Debug, Clone, Default)]
pub struct FbxModel {
    pub name: String,
    /// `LimbNode`, `Root`, `Null`, `Mesh` and others.
    pub kind: String,
    /// The index of the model it hangs on.
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub properties: FbxProperties,
}

impl FbxModel {
    pub(crate) fn is_joint(&self) -> bool {
        self.kind == "LimbNode" || self.kind == "Root"
    }
}

/// A take: its time span and curves.
#[derive(Debug, Clone, Default)]
pub struct FbxAnimationStack {
    pub id: i64,
    pub name: String,
    /// In FBX's units of time, see [`crate::TICKS_PER_SECOND`].
    pub start: i64,
    pub stop: i64,
    /// How many of its curve nodes aren't on the base layer. They are ignored.
    pub curve_nodes_on_other_layers: usize,
    layers: Vec<i64>,
    /// The base layer's curve nodes. Takes may share a layer.
    base: Arc<CurveNodesByProperty>,
}

/// Indices of curve nodes by the model and the property that they drive.
type CurveNodesByProperty = HashMap<usize, HashMap<String, usize>>;

impl FbxAnimationStack {
    /// The properties of a model that the take animates.
    pub fn animated_properties(&self, model: usize) -> impl Iterator<Item = &str> {
        self.base.get(&model).into_iter().flat_map(|properties| properties.keys().map(String::as_str))
    }

    /// Whether the take moves a model.
    pub fn animates_transform_of(&self, model: usize) -> bool {
        self.animated_properties(model).any(|property| property.starts_with("Lcl "))
    }

    pub(crate) fn animates(&self, model: usize, property: &str) -> bool {
        self.base.get(&model).is_some_and(|properties| properties.contains_key(property))
    }
}

/// Up to three curves that drive one property of one model.
#[derive(Debug, Clone, Default)]
struct CurveNode {
    model: Option<usize>,
    property: String,
    /// Indices of the curves of `d|X`, `d|Y` and `d|Z`.
    curves: [Option<usize>; 3],
    defaults: [Option<f64>; 3],
}

impl FbxScene {
    /// The file's axes and units for people, such as `up +Y, front +Z, unit 100 cm`.
    pub fn axis_summary(&self) -> String {
        let unit = dotnet::rounded_text(self.unit_scale_factor, 3);
        format!("up {}, front {}, unit {unit} cm", self.axes.up.name(), self.axes.front.name())
    }

    /// Turns the file's space into Y up, Z front, X across, in metres.
    pub fn to_canonical(&self) -> Matrix4x4 {
        let FbxAxes { up, front, coord } = self.axes;
        let mut axes = Matrix4x4::IDENTITY.rows();
        let mut used = [false; 3];
        for (from, to) in [(up, [0.0, 1.0, 0.0]), (front, [0.0, 0.0, 1.0]), (coord, [1.0, 0.0, 0.0])] {
            let Some(axis) = usize::try_from(from.axis).ok().filter(|&axis| axis < 3 && !used[axis]) else {
                // Not three axes: as if they were the usual ones
                axes = Matrix4x4::IDENTITY.rows();
                break;
            };
            used[axis] = true;
            let sign = if from.is_negative() { -1.0 } else { 1.0 };
            let [x, y, z] = to.map(|v: f32| v * sign);
            axes[axis] = Vector4::new(x, y, z, 0.0);
        }
        let metres = (self.unit_scale_factor / 100.0) as f32;
        Matrix4x4::from_rows(axes) * Matrix4x4::from_scale(Vector3::splat(metres))
    }
}
