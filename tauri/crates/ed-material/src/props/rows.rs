use std::collections::{HashMap, HashSet};

use sb_assets::mtd::{BlendMode, LightingType};
use sb_contract::list::VanillaStatus;
use sb_contract::props::{Choice, Options};
use sb_contract::{Cell, Decoration, PropertyRow, Widget};
use sb_fields::Value as FieldValue;
use sb_params::format_f32;
use sb_settings::settings::MaterialEditorSettings;
use sb_settings::Localization;
use serde::Serialize;

use super::meta::MaterialMeta;
use super::search::Search;
use super::PropertySection;
use crate::material::{
    is_blank, key_of, short_name, EntryList, EntryRef, Material, MaterialSource, ShaderInfo, Value, ValueType,
};

/// What a field shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown<'a> {
    Text(&'a str),
    /// The key, the one that its text asks for, and the field with that text.
    Key(u32, u32, &'static str),
    Type(ValueType),
    Value(Value),
    Vector(f32, f32),
}

/// The decoration `material-entry` of a param, sampler or texture: what its menu needs.
#[derive(Debug, Clone, Serialize)]
pub struct EntryMark {
    pub list: EntryList,
    pub index: usize,
    pub name: String,
    /// Against the entry of the game's material with the same name. It can be reverted when it is `Modified`. Always
    /// `None` when the material as a whole is new or as in the game.
    pub vanilla: VanillaStatus,
}

/// The decoration `material-uses` of a param, sampler or texture (`MaterialShaderPanel.DisplayUses`).
#[derive(Debug, Clone, Serialize)]
pub struct EntryUses {
    /// The first use, with the number of the others: `Engine · Blend mode (+2)`.
    pub text: String,
    pub all: Vec<String>,
}

/// The fields of a material but its lists, in the order of C#.
fn material_fields(material: &Material) -> Vec<(&'static str, Shown<'_>)> {
    match material {
        Material::Mtd(mtd) => {
            vec![("ShaderPath", Shown::Text(&mtd.shader_path)), ("Description", Shown::Text(&mtd.description))]
        }
        Material::Matbin(matbin) => vec![
            ("ShaderPath", Shown::Text(&matbin.shader_path)),
            ("SourcePath", Shown::Text(&matbin.source_path)),
            ("Key", Shown::Key(matbin.key, key_of(&matbin.source_path), "SourcePath")),
        ],
    }
}

/// The fields of an entry in the order of C#. One without a value is a list, or the value of an MTD param without a type.
pub fn entry_fields(entry: EntryRef<'_>) -> Vec<(&'static str, Option<Shown<'_>>)> {
    let name = Some(Shown::Text(entry.name()));
    let key = |source| entry.keys().map(|(own, expected)| Shown::Key(own, expected, source));
    let value = || entry.value().filter(|value| *value != Value::None).map(Shown::Value);
    let of_type = || entry.value().and_then(|value| value.value_type()).map(Shown::Type);
    match entry {
        EntryRef::MtdParam(_) => vec![("Name", name), ("Type", of_type()), ("Value", value())],
        EntryRef::MatbinParam(_) => {
            vec![("Name", name), ("Value", value()), ("Key", key("Name")), ("Type", of_type())]
        }
        EntryRef::Sampler(sampler) => vec![
            ("Type", name),
            ("Path", Some(Shown::Text(&sampler.path))),
            ("Key", key("Type")),
            ("Unk14", Some(Shown::Vector(sampler.unk14.x, sampler.unk14.y))),
        ],
        EntryRef::Texture(texture) => vec![
            ("Type", name),
            ("Extended", Some(Shown::Value(Value::Bool(texture.extended)))),
            ("UVNumber", Some(Shown::Value(Value::Ints(vec![texture.uv_number])))),
            ("ShaderDataIndex", Some(Shown::Value(Value::Ints(vec![texture.shader_data_index])))),
            ("Path", Some(Shown::Text(&texture.path))),
            ("UnkFloats", None),
        ],
    }
}

/// What the grid of one material is made with.
pub struct Grid<'a> {
    pub words: &'a Localization,
    pub settings: &'a MaterialEditorSettings,
    pub meta: &'a MaterialMeta,
    pub material: &'a Material,
    pub shader: ShaderInfo,
    /// The game's, when the project changed it.
    pub vanilla: Option<&'a Material>,
    pub search: Option<Search>,
    /// The paths of the groups that the user closed.
    pub closed: HashSet<&'a str>,
    pub rows: Vec<PropertyRow>,
}

/// Where a field is, for its row.
struct Place<'a> {
    /// The C# class, `MATBIN+Param`.
    class: &'a str,
    /// With a dot at the end if it isn't empty.
    path: &'a str,
    depth: u8,
    /// The name of the param whose value it is. Some have an input of their own.
    param: Option<&'a str>,
}

impl Grid<'_> {
    pub fn rows(mut self, section: PropertySection) -> Vec<PropertyRow> {
        let material = self.material;
        if section == PropertySection::Textures {
            self.list(material.texture_list());
            return self.rows;
        }
        let place = Place { class: self.source().name(), path: "", depth: 0, param: None };
        let vanilla = self.vanilla.map(material_fields).unwrap_or_default();
        for (index, (name, shown)) in material_fields(material).into_iter().enumerate() {
            let (label, _) = self.texts(place.class, name);
            if self.search.as_ref().is_none_or(|search| search.finds(name, &label, Some(&shown))) {
                let vanilla = vanilla.get(index).map(|(_, shown)| shown);
                self.field(&place, name, &shown, vanilla);
            }
        }
        self.list(EntryList::Params);
        self.rows
    }

    fn source(&self) -> MaterialSource {
        self.material.source()
    }

    /// The label and the description of a field.
    fn texts(&self, class: &str, name: &str) -> (String, String) {
        let meta = self.meta.field(self.source(), class, name);
        let shown = meta.filter(|_| self.settings.MaterialEditor_Properties_Display_Community_Names);
        let label = shown.map_or(name, |meta| meta.name.as_deref().unwrap_or_default());
        (label.to_owned(), meta.and_then(|meta| meta.description.clone()).unwrap_or_default())
    }

    fn list(&mut self, list: EntryList) {
        let (material, vanilla) = (self.material, self.vanilla);
        let class = self.source().name();
        let (label, help) = self.texts(class, list.name());
        // With the list itself all of its entries are found
        let search = self.search.take().filter(|search| !search.finds(list.name(), &label, None));
        let entries: Vec<_> = material.list(list).enumerate().collect();
        let count = entries.len();
        let is_found = |entry: &EntryRef| search.as_ref().is_none_or(|search| search.finds_in(*entry));
        let entries: Vec<_> = entries.into_iter().filter(|(_, entry)| is_found(entry)).collect();
        if search.is_some() && entries.is_empty() {
            return;
        }
        let mut row = PropertyRow {
            label: label.clone(),
            help: help.clone(),
            children: entries.len() as u32,
            ..PropertyRow::new(list.name(), Widget::List { resizable: true }, count.to_string())
        };
        self.mark_type(&mut row, &format!("List<{class}.{}>", entry_class(list)));
        let is_open = !self.closed.contains(&*row.path);
        self.rows.push(row);
        if !is_open {
            return;
        }

        let mut of_game = HashMap::new();
        for entry in vanilla.iter().flat_map(|vanilla| vanilla.list(list)) {
            of_game.entry(entry.name()).or_insert(entry);
        }
        for (index, entry) in entries {
            let same = of_game.get(entry.name()).copied();
            self.entry(list, index, entry, same, &label, &help);
        }
    }

    fn entry(
        &mut self,
        list: EntryList,
        index: usize,
        entry: EntryRef,
        vanilla: Option<EntryRef>,
        list_label: &str,
        list_help: &str,
    ) {
        let class = entry_class(list);
        let status = match vanilla {
            _ if self.vanilla.is_none() => VanillaStatus::None,
            None => VanillaStatus::Added,
            Some(vanilla) if entry.is_same(vanilla) => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
        };
        let state = match status {
            VanillaStatus::Added => self.words.get("MAT_Vanilla_Entry_Added_TT"),
            VanillaStatus::Modified => self.words.get("MAT_Vanilla_Entry_Modified_TT"),
            _ => "",
        };
        let mark = EntryMark { list, index, name: entry.name().to_owned(), vanilla: status };
        let mut row = PropertyRow {
            label: format!("{list_label}: {index} · {}", entry.name()),
            help: format!("{list_help}\n{state}").trim().to_owned(),
            depth: 1,
            decorations: vec![custom("material-entry", &mark)],
            ..PropertyRow::new(format!("{}[{index}]", list.name()), Widget::Group, class)
        };
        row.cells[0].differs = matches!(status, VanillaStatus::Added | VanillaStatus::Modified);
        let uses: Vec<_> = self.shader.uses(entry).iter().map(|of| of.text(&self.shader, self.words)).collect();
        if let Some(first) = uses.first() {
            let others = uses.len() - 1;
            let text = if others == 0 { first.clone() } else { format!("{first} (+{others})") };
            row.decorations.push(custom("material-uses", &EntryUses { text, all: uses }));
        }
        let fields = entry_fields(entry);
        row.children = fields.len() as u32;
        self.mark_type(&mut row, &format!("{}.{class}", self.source().name()));
        let is_open = !self.closed.contains(&*row.path);
        let path = format!("{}.", row.path);
        self.rows.push(row);
        if !is_open {
            return;
        }

        let place = Place {
            class: &format!("{}+{class}", self.source().name()),
            path: &path,
            depth: 2,
            param: entry.value().map(|_| entry.name()),
        };
        let of_game = vanilla.map(entry_fields).unwrap_or_default();
        for (index, (name, shown)) in fields.iter().enumerate() {
            let of_game = of_game.get(index).and_then(|(_, shown)| shown.as_ref());
            match (shown, entry) {
                (Some(shown), _) => self.field(&place, name, shown, of_game),
                (None, EntryRef::Texture(texture)) => {
                    let floats = |entry| match entry {
                        EntryRef::Texture(texture) => &texture.unk_floats[..],
                        _ => &[],
                    };
                    self.floats(&place, name, &texture.unk_floats, vanilla.map(floats));
                }
                (None, _) => self.no_value(&place, name),
            }
        }
    }

    /// The value of a param without a type.
    fn no_value(&mut self, place: &Place, name: &str) {
        let (label, help) = self.texts(place.class, name);
        let mut row = PropertyRow { read_only: true, ..row_of(place, name, Widget::Text { multiline: false }) };
        (row.label, row.help) = (label, help);
        self.rows.push(row);
    }

    fn floats(&mut self, place: &Place, name: &str, values: &[f32], vanilla: Option<&[f32]>) {
        let (label, help) = self.texts(place.class, name);
        let mut row = row_of(place, name, Widget::List { resizable: true });
        (row.label, row.help) = (label.clone(), help);
        row.children = values.len() as u32;
        row.cells = vec![Cell::new(values.len().to_string())];
        self.mark_type(&mut row, "List<Single>");
        let is_open = !self.closed.contains(&*row.path);
        self.rows.push(row);
        if !is_open {
            return;
        }
        let place = Place { depth: place.depth + 1, param: None, ..*place };
        for (index, value) in values.iter().enumerate() {
            let shown = |value: f32| Shown::Value(Value::Floats(vec![value]));
            let vanilla = vanilla.and_then(|vanilla| vanilla.get(index)).map(|value| shown(*value));
            self.field(&place, &format!("{name}[{index}]"), &shown(*value), vanilla.as_ref());
            if let Some(row) = self.rows.last_mut() {
                row.label = format!("{label}[{index}]");
            }
        }
    }

    fn field(&mut self, place: &Place, name: &str, shown: &Shown, vanilla: Option<&Shown>) {
        let source = self.source();
        let (label, description) = self.texts(place.class, name);
        let param = place.param.filter(|_| name == "Value").unwrap_or_default();
        let mut row = row_of(place, name, self.widget(shown, param));
        row.label = label;
        row.help = format!("{description}\n{}", self.type_hint(shown)).trim().to_owned();
        row.cells = vec![Cell { text: parts(shown), ..Cell::default() }];
        row.cells[0].differs = vanilla.is_some_and(|vanilla| !is_same(shown, vanilla));
        let mut intensity = None;
        match shown {
            Shown::Key(own, expected, text) => {
                row.read_only = true;
                let hint = self.words.format("MAT_Properties_Derived_Key_TT", &[text]);
                row.decorations.push(Decoration::hint(hint));
                if own != expected {
                    let expected = format!("{expected:08X}");
                    let text = self.words.format("MAT_Properties_Stale_Key_TT", &[text, &expected]);
                    row.decorations.push(Decoration::Warning { text, tip: None });
                    row.decorations.push(custom("material-fix-key", &()));
                }
            }
            Shown::Text(path) if name == "Path" && !is_blank(path) => {
                row.decorations.push(custom("material-texture", &short_name(path)));
            }
            // A colour has four parts at most, and the fifth is none of it
            Shown::Value(Value::Floats(values)) if matches!(row.widget, Widget::Color { .. }) && values.len() == 5 => {
                row.cells[0].text.truncate(4);
                let mut part = row_of(place, "Value[4]", Widget::Number { step: Some(speed(&values[4..])) });
                part.label = self.words.get("MAT_Properties_Color_Intensity").to_owned();
                part.help = self.words.get("MAT_Properties_Color_Intensity_TT").to_owned();
                part.cells = vec![Cell::new(float_text(values[4]))];
                part.cells[0].differs = match vanilla {
                    Some(Shown::Value(Value::Floats(vanilla))) => vanilla.get(4) != Some(&values[4]),
                    _ => false,
                };
                intensity = Some(part);
            }
            _ => {}
        }
        self.mark_type(&mut row, &type_name(shown, source));
        self.rows.push(row);
        self.rows.extend(intensity);
    }

    fn widget(&self, shown: &Shown, param: &str) -> Widget {
        let is_matbin = self.source() == MaterialSource::Matbin;
        match shown {
            Shown::Text(text) => Widget::Text { multiline: text.contains('\n') },
            Shown::Key(..) => Widget::Text { multiline: false },
            Shown::Type(_) => {
                let source = self.source();
                let choice = |ty: ValueType| Choice {
                    value: ty.name().to_owned(),
                    label: format!("{}: {}", ty.number(source), ty.name()),
                };
                Widget::Enum { options: Options::Inline(ValueType::choices(source).map(choice).collect()) }
            }
            Shown::Vector(x, y) => vector(&["X", "Y"], speed(&[*x, *y])),
            Shown::Value(Value::None) => Widget::Text { multiline: false },
            Shown::Value(Value::Bool(_)) => Widget::Bool,
            Shown::Value(Value::Ints(values)) => match (param, &values[..]) {
                // A MATBIN can have numbers that mean nothing here
                ("g_BlendMode", [value]) if !is_matbin || BLEND_MODES.iter().any(|mode| *mode as i32 == *value) => {
                    options(&blend_modes())
                }
                ("g_LightingType", [_]) if !is_matbin => options(&lighting_types()),
                (_, [_]) => Widget::Number { step: Some(1.0) },
                _ => vector(&["X", "Y"], 1.0),
            },
            Shown::Value(Value::Floats(values)) => match values.len() {
                1 => Widget::Number { step: Some(speed(values)) },
                count @ 3..=5 if is_color(param) => Widget::Color { alpha: count > 3, max: 1.0 },
                count => vector(&["X", "Y", "Z", "W", "V"][..count.min(5)], speed(values)),
            },
        }
    }

    /// What the type of a field allows, as C# has it in the tooltip.
    fn type_hint(&self, shown: &Shown) -> String {
        let of_value = |name: &str, range: Option<(String, String)>| {
            let mut text = self.words.format("MAT_Properties_FieldHint_Value_Type", &[&name]);
            if let Some((min, max)) = range {
                text += &self.words.format("MAT_Properties_FieldHint_Value_Min_Max", &[&min, &max]);
            }
            text
        };
        let name = type_name(shown, self.source());
        match shown {
            Shown::Text(text) => {
                let mut hint = self.words.format("MAT_Properties_FieldHint_String_Type", &[&name]);
                if !text.is_empty() {
                    let length = text.encode_utf16().count();
                    hint += &self.words.format("MAT_Properties_FieldHint_String_Length", &[&length]);
                }
                hint
            }
            Shown::Key(..) => of_value(&name, Some((u32::MIN.to_string(), u32::MAX.to_string()))),
            Shown::Value(Value::Ints(values)) if values.len() == 1 => {
                of_value(&name, Some((i32::MIN.to_string(), i32::MAX.to_string())))
            }
            Shown::Value(Value::Floats(values)) if values.len() == 1 => {
                of_value(&name, Some((format_f32(f32::MIN), format_f32(f32::MAX))))
            }
            Shown::Value(Value::Ints(_) | Value::Floats(_)) => {
                let (element, count) = (name.trim_end_matches("[]"), parts(shown).len());
                let hint = self.words.format("MAT_Properties_FieldHint_Array_Type", &[&element]);
                hint + &self.words.format("MAT_Properties_FieldHint_Array_Length", &[&count])
            }
            Shown::Value(Value::None) => String::new(),
            Shown::Type(_) | Shown::Vector(..) | Shown::Value(Value::Bool(_)) => of_value(&name, None),
        }
    }

    fn mark_type(&self, row: &mut PropertyRow, name: &str) {
        if self.settings.MaterialEditor_Properties_Display_Type_Column {
            row.decorations.push(custom("material-type", &name));
        }
    }
}

fn entry_class(list: EntryList) -> &'static str {
    match list {
        EntryList::Params => "Param",
        EntryList::Samplers => "Sampler",
        EntryList::Textures => "Texture",
    }
}

fn row_of(place: &Place, name: &str, widget: Widget) -> PropertyRow {
    let path = format!("{}{name}", place.path);
    PropertyRow { path, depth: place.depth, ..PropertyRow::new(name, widget, "") }
}

fn custom(name: &str, data: &impl Serialize) -> Decoration {
    Decoration::Custom { name: name.to_owned(), data: serde_json::to_value(data).unwrap_or_default() }
}

fn vector(labels: &[&str], step: f64) -> Widget {
    Widget::Vector { labels: labels.iter().map(|&label| label.to_owned()).collect(), step: Some(step) }
}

const BLEND_MODES: [BlendMode; 20] = [
    BlendMode::Normal,
    BlendMode::TexEdge,
    BlendMode::Blend,
    BlendMode::Water,
    BlendMode::Add,
    BlendMode::Sub,
    BlendMode::Mul,
    BlendMode::AddMul,
    BlendMode::SubMul,
    BlendMode::WaterWave,
    BlendMode::LSNormal,
    BlendMode::LSTexEdge,
    BlendMode::LSBlend,
    BlendMode::LSWater,
    BlendMode::LSAdd,
    BlendMode::LSSub,
    BlendMode::LSMul,
    BlendMode::LSAddMul,
    BlendMode::LSSubMul,
    BlendMode::LSWaterWave,
];

const LIGHTING_TYPES: [LightingType; 3] =
    [LightingType::None, LightingType::HemDirDifSpcx3, LightingType::HemEnvDifSpc];

/// The names of an enum with their numbers.
fn options(names: &[(i32, String)]) -> Widget {
    let choice = |(value, name): &(i32, String)| Choice { value: value.to_string(), label: format!("{value}: {name}") };
    Widget::Enum { options: Options::Inline(names.iter().map(choice).collect()) }
}

fn blend_modes() -> Vec<(i32, String)> {
    BLEND_MODES.map(|mode| (mode as i32, format!("{mode:?}"))).to_vec()
}

fn lighting_types() -> Vec<(i32, String)> {
    LIGHTING_TYPES.map(|ty| (ty as i32, format!("{ty:?}"))).to_vec()
}

/// Whether a param holds a colour: an input of a shader, `..snp_0_color_3`, or one of the engine, `g_DiffuseMapColor`.
fn is_color(name: &str) -> bool {
    if name.ends_with("Color") {
        return true;
    }
    let without_digits = |text: &'_ str| -> Option<usize> {
        let start = text.trim_end_matches(|c: char| c.is_numeric()).len();
        (start < text.len()).then_some(start)
    };
    let shader_input = || {
        let rest = &name[..without_digits(name)?];
        let rest = rest.strip_suffix("_color_")?;
        let rest = rest[..without_digits(rest)?].strip_suffix("snp_")?;
        (rest.is_empty() || rest.ends_with('_')).then_some(())
    };
    shader_input().is_some()
}

/// What one step of a drag adds: about a hundredth of the value, so that small and large ones both move at a usable rate.
/// It has one digit, or the values would get long.
pub(super) fn speed(values: &[f32]) -> f64 {
    let largest = values.iter().map(|value| value.abs()).fold(0.0, f32::max);
    let speed = f64::from(largest * 0.01).clamp(0.001, 1e30);
    format!("{speed:.0e}").parse().unwrap_or(0.001)
}

/// The C# name of the type of a field.
fn type_name(shown: &Shown, source: MaterialSource) -> String {
    match shown {
        Shown::Text(_) => "String".to_owned(),
        Shown::Key(..) => "UInt32".to_owned(),
        Shown::Type(_) => format!("{}.ParamType", source.name()),
        Shown::Vector(..) => "Vector2".to_owned(),
        Shown::Value(value) => value_type_name(value).to_owned(),
    }
}

pub fn value_type_name(value: &Value) -> &'static str {
    match value {
        Value::None => "Object",
        Value::Bool(_) => "Boolean",
        Value::Ints(values) if values.len() == 1 => "Int32",
        Value::Ints(_) => "Int32[]",
        Value::Floats(values) if values.len() == 1 => "Single",
        Value::Floats(_) => "Single[]",
    }
}

fn float_text(value: f32) -> String {
    sb_core::props::format(&FieldValue::F32(value))
}

/// One text for each part, as `core-props` prints them.
fn parts(shown: &Shown) -> Vec<String> {
    match shown {
        Shown::Text(text) => vec![(*text).to_owned()],
        Shown::Key(key, ..) => vec![format!("{key:08X}")],
        Shown::Type(ty) => vec![ty.name().to_owned()],
        Shown::Vector(x, y) => vec![float_text(*x), float_text(*y)],
        Shown::Value(Value::None) => vec![String::new()],
        Shown::Value(Value::Bool(value)) => vec![sb_core::props::format(&FieldValue::Bool(*value))],
        Shown::Value(Value::Ints(values)) => values.iter().map(i32::to_string).collect(),
        Shown::Value(Value::Floats(values)) => values.iter().map(|value| float_text(*value)).collect(),
    }
}

fn is_same(a: &Shown, b: &Shown) -> bool {
    match (a, b) {
        (Shown::Value(a), Shown::Value(b)) => a.is_same(b),
        (Shown::Vector(x, y), Shown::Vector(other_x, other_y)) => {
            Value::Floats(vec![*x, *y]).is_same(&Value::Floats(vec![*other_x, *other_y]))
        }
        _ => a == b,
    }
}
