//! The settings of Configuration.json by their C# names, over the sections of `sections.rs`.

use sb_contract::{AppError, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::json::{from_node, to_node, Node, Object};
use super::sections::{Settings, ViewportGridRootAxis, ViewportGridSet, ViewportGridSettings};

macro_rules! sections {
    ($($(#[$about:meta])* $section:ident: $Type:ident { $($key:ident: $type:ty = $default:expr,)* })*) => {
        $(
            #[allow(non_snake_case)]
            #[derive(Debug, Clone, PartialEq, ts_rs::TS)]
            pub struct $Type {
                $(pub $key: $type,)*
            }

            impl Default for $Type {
                fn default() -> Self {
                    Self { $($key: $default,)* }
                }
            }
        )*

        /// Configuration.json (`CFG`). The sections exist only in the program: in the file all settings are in one object
        /// under these names.
        #[allow(non_snake_case)]
        #[derive(Debug, Clone, PartialEq, ts_rs::TS)]
        pub struct Settings {
            pub Param_Export_Delimiter: String,
            $($(#[$about])* #[ts(flatten)] pub $section: $Type,)*
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { Param_Export_Delimiter: ",".to_owned(), $($section: $Type::default(),)* }
            }
        }

        impl Settings {
            /// Hands every setting to `each`, in the order of the file.
            pub(super) fn visit(&self, each: &mut dyn FnMut(&'static str, &dyn super::values::Setting)) {
                each("Param_Export_Delimiter", &self.Param_Export_Delimiter);
                $($(each(stringify!($key), &self.$section.$key);)*)*
            }

            pub(super) fn setting(&mut self, key: &str) -> Option<&mut dyn super::values::Setting> {
                Some(match key {
                    "Param_Export_Delimiter" => &mut self.Param_Export_Delimiter,
                    $($(stringify!($key) => &mut self.$section.$key,)*)*
                    _ => return None,
                })
            }
        }
    };
}
pub(super) use sections;

pub(super) trait Setting {
    /// An error for a number JSON can't hold.
    fn node(&self) -> Result<Node>;
    fn read(&mut self, node: &Node) -> Result<()>;
}

impl<T: Serialize + DeserializeOwned> Setting for T {
    fn node(&self) -> Result<Node> {
        let node = to_node(self)?;
        // No setting is ever null, so this was a number: serde_json writes NaN and the infinities like that
        match has_null(&node) {
            true => Err(AppError::invalid("The number is too large")),
            false => Ok(node),
        }
    }

    fn read(&mut self, node: &Node) -> Result<()> {
        let value: T = from_node(node)?;
        value.node()?;
        *self = value;
        Ok(())
    }
}

fn has_null(node: &Node) -> bool {
    match node {
        Node::Null => true,
        Node::List(items) => items.iter().any(has_null),
        Node::Object(members) => members.values().any(has_null),
        _ => false,
    }
}

impl Settings {
    /// All settings as Configuration.json has them. A number that JSON can't hold is left out, so that the file keeps the
    /// value it has.
    pub(super) fn to_object(&self) -> Object {
        let mut object = Object::new();
        self.visit(&mut |key, setting| {
            if let Ok(node) = setting.node() {
                object.insert(key.to_owned(), node);
            }
        });
        object
    }

    /// Reads a file over the defaults. A setting that can't be read keeps its default and is reported.
    pub(super) fn from_object(object: &Object) -> (Self, Vec<(String, AppError)>) {
        let mut settings = Self::default();
        let mut problems = Vec::new();
        for (key, node) in object.iter().filter(|(_, node)| **node != Node::Null) {
            if let Some(Err(error)) = settings.setting(key).map(|setting| setting.read(node)) {
                problems.push((key.clone(), error));
            }
        }
        (settings, problems)
    }

    /// The names of the settings that differ.
    pub fn changed_keys(&self, other: &Self) -> Vec<&'static str> {
        let other = other.to_object();
        let mut keys = Vec::new();
        self.visit(&mut |key, setting| {
            if setting.node().ok().as_ref() != other.get(key) {
                keys.push(key);
            }
        });
        keys
    }

    /// Puts values that would break the program back in their range, as `CFG` does when it loads.
    pub fn correct(&mut self) {
        // "|" separates the values of an array in a CSV
        if matches!(self.Param_Export_Delimiter.as_str(), "" | "|") {
            self.Param_Export_Delimiter = ",".to_owned();
        }
        let default = Self::default().interface;
        let clamp = |value: &mut f32, min, max, default| {
            *value = if value.is_finite() { value.clamp(min, max) } else { default };
        };
        let interface = &mut self.interface;
        clamp(&mut interface.Interface_UI_Scale, 0.5, 4.0, default.Interface_UI_Scale);
        clamp(&mut interface.Interface_Font_Size, 8.0, 32.0, default.Interface_Font_Size);
    }

    /// `ViewportGridSettingsMigration`: files from before the grid sets had each value of a grid under a name of its own.
    pub(super) fn migrate_grids(&mut self, file: &Object) {
        if !file.contains_key("MapEditor_Grids") {
            migrate_set(file, "MapEditor", &mut self.map_editor.MapEditor_Grids, true);
        }
        let has_model_grids = file.contains_key("ModelEditor_Grids");
        if !has_model_grids {
            migrate_set(file, "ModelEditor", &mut self.model_editor.ModelEditor_Grids, false);
        }
        // The Time Act Editor used the Model Editor's grids
        if !file.contains_key("TimeActEditor_Grids") && !has_model_grids {
            self.time_act_editor.TimeActEditor_Grids = self.model_editor.ModelEditor_Grids.clone();
        }
    }
}

fn migrate_set(file: &Object, editor: &str, set: &mut ViewportGridSet, has_snap: bool) {
    let grids = [("Primary", &mut set.Primary), ("Secondary", &mut set.Secondary), ("Tertiary", &mut set.Tertiary)];
    for (kind, grid) in grids {
        read(file, &format!("{editor}_Display{kind}Grid"), &mut grid.Display);
        migrate_grid(file, &format!("{editor}_{kind}Grid"), grid, has_snap);
    }
}

fn migrate_grid(file: &Object, name: &str, grid: &mut ViewportGridSettings, has_snap: bool) {
    read(file, &format!("{name}_Size"), &mut grid.Size);
    read(file, &format!("{name}_SectionSize"), &mut grid.SectionSize);
    if let Some(Node::Object(color)) = file.get(&format!("{name}_Color")) {
        read(color, "X", &mut grid.Color.x);
        read(color, "Y", &mut grid.Color.y);
        read(color, "Z", &mut grid.Color.z);
    }
    read(file, &format!("{name}_Position_X"), &mut grid.Position.x);
    read(file, &format!("{name}_Position_Y"), &mut grid.Position.y);
    read(file, &format!("{name}_Position_Z"), &mut grid.Position.z);
    read(file, &format!("{name}_Rotation_X"), &mut grid.Rotation.x);
    read(file, &format!("{name}_Rotation_Y"), &mut grid.Rotation.y);
    read(file, &format!("{name}_Rotation_Z"), &mut grid.Rotation.z);

    if has_snap {
        read(file, &format!("{name}_Configure_ApplyPosition_X"), &mut grid.SnapPosition_X);
        read(file, &format!("{name}_Configure_ApplyPosition_Y"), &mut grid.SnapPosition_Y);
        read(file, &format!("{name}_Configure_ApplyPosition_Z"), &mut grid.SnapPosition_Z);
        read(file, &format!("{name}_Configure_ApplyRotation_X"), &mut grid.SnapRotation_X);
        read(file, &format!("{name}_Configure_ApplyRotation_Y"), &mut grid.SnapRotation_Y);
        read(file, &format!("{name}_Configure_ApplyRotation_Z"), &mut grid.SnapRotation_Z);

        let mut axis = grid.RootAxis;
        read(file, &format!("{name}_Configure_RootAxis"), &mut axis);
        if [ViewportGridRootAxis::X, ViewportGridRootAxis::Y, ViewportGridRootAxis::Z].contains(&axis) {
            grid.RootAxis = axis;
        }
    }
}

/// Values of another type are skipped.
fn read(file: &Object, key: &str, value: &mut dyn Setting) {
    if let Some(node) = file.get(key) {
        let _ = value.read(node);
    }
}
