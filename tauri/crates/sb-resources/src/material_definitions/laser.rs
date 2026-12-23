//! AC6's energy effects: laser blades, energy wings and thrusters, from `AC6_Laser.json`.

use std::collections::HashMap;

use sb_io::{Vector2, Vector3, Vector4};
use serde::{Deserialize, Serialize};

use super::paint::color_times_intensity;
use super::values::{parse_float, parse_int};
use super::{Deformer, MaterialDefinition, ShaderTable, Surface};

/// An energy effect (`P[LaserBlade]_001`), unlit and additive. Its textures, colors and values are by role, and the shader
/// knows what each role does.
///
/// Textures are sampler slots (`3` is `Texture2D_3`), colors and values are params or numbers. A color is its rgb times its
/// intensity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct LaserRecipe {
    /// Edge, Core, Distort, Flow, Mask, Displace, Extra.
    pub textures: HashMap<String, String>,
    /// Core, Edge, Flow, Extra, Rim, Vertex.
    pub colors: HashMap<String, String>,
    pub values: HashMap<String, String>,
    /// The permutations with the view-angle rim. None if this isn't there.
    pub rim_permutations: Option<Vec<i32>>,
    /// The permutations with the extra texture. None if this isn't there.
    pub extra_permutations: Option<Vec<i32>>,
    /// The shader's own values for params a material leaves out. A color is r, g, b, a, intensity.
    pub defaults: HashMap<String, Vec<f32>>,
}

/// A [`LaserRecipe`] with the values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedLaser {
    /// Role to sampler type, `None` where the material has no texture.
    pub types: HashMap<String, Option<String>>,
    /// Role to rgb (times the intensity) and alpha.
    pub colors: HashMap<String, Vector4>,
    /// Role to its components. A single value is x.
    pub values: HashMap<String, Vector4>,
    pub rim: bool,
    pub extra: bool,
}

/// What is missing is 0.
impl ResolvedLaser {
    pub fn texture_type(&self, role: &str) -> Option<&str> {
        self.types.get(role)?.as_deref()
    }

    pub fn color(&self, role: &str) -> Vector4 {
        self.colors.get(role).copied().unwrap_or_default()
    }

    pub fn value(&self, role: &str) -> f32 {
        self.all(role).x
    }

    pub fn value2(&self, role: &str) -> Vector2 {
        let value = self.all(role);
        Vector2::new(value.x, value.y)
    }

    pub fn value3(&self, role: &str) -> Vector3 {
        let value = self.all(role);
        Vector3::new(value.x, value.y, value.z)
    }

    fn all(&self, role: &str) -> Vector4 {
        self.values.get(role).copied().unwrap_or_default()
    }
}

impl MaterialDefinition {
    /// It is drawn by a path of its own: unlit, blended as its `g_BlendMode` says, its vertices moved by
    /// [`Deformer::Laser`].
    pub(super) fn resolve_laser(&mut self, table: &ShaderTable, permutation: i32) {
        let Some(recipe) = table.laser.get(&self.shader_name) else {
            return;
        };
        // The shader's own values where the material leaves the param out
        let raw = |expression: &String| -> Vec<f32> {
            if let Some(number) = parse_float(expression, false) {
                return vec![number, number, number, 1.0, 1.0];
            }
            let own = self.params.get(expression).map(<[f32]>::to_vec);
            own.or_else(|| recipe.defaults.get(expression).cloned()).unwrap_or_default()
        };
        let has = |list: &Option<Vec<i32>>| list.as_ref().is_some_and(|list| list.contains(&permutation));

        let types = recipe.textures.iter();
        let colors = recipe.colors.iter();
        let values = recipe.values.iter();
        self.laser = Some(ResolvedLaser {
            types: types.map(|(role, slot)| (role.clone(), self.type_with_file(parse_int(slot)))).collect(),
            colors: colors
                .map(|(role, color)| (role.clone(), color_times_intensity(&raw(color)).unwrap_or_default()))
                .collect(),
            values: values
                .map(|(role, value)| {
                    let value = raw(value);
                    let part = |i: usize| value.get(i).copied().unwrap_or(0.0);
                    (role.clone(), Vector4::new(part(0), part(1), part(2), part(3)))
                })
                .collect(),
            rim: has(&recipe.rim_permutations),
            extra: has(&recipe.extra_permutations),
        });
        self.surface = Surface::Laser;
        self.deformer = Deformer::Laser;
        self.leave_layers();
        self.paint = None;
    }
}
