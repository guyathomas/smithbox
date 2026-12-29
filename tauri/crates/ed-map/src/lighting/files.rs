//! Which GPARAMs a map has, and what they say at a time of day. C#: the parts of `GparamLightingBank` that find files and values.

use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use parking_lot::Mutex;
use sb_containers::ReadOptions;
use sb_contract::{Project, Result};
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_params::Value as Cell;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, Param};
use sb_settings::ViewportSettings;

/// The GPARAMs of a project as they are saved. They are read once, until they are [forgotten](Self::clear).
#[derive(Default)]
pub struct StoredGparams(Mutex<HashMap<String, Option<Arc<Gparam>>>>);

impl StoredGparams {
    /// `None` if it isn't there or can't be read, which is in the log once
    pub fn get(&self, project: &ProjectModel, name: &str) -> Option<Arc<Gparam>> {
        self.get_with(project, name, &ReadOptions::default())
    }

    pub(crate) fn get_with(&self, project: &ProjectModel, name: &str, options: &ReadOptions) -> Option<Arc<Gparam>> {
        let key = name.to_ascii_lowercase();
        if let Some(known) = self.0.lock().get(&key) {
            return known.clone();
        }
        // Match the worker's Bloodborne preference for a loose GPARAM over its binder.
        let file = project
            .locator
            .list(FileKind::Gparams)
            .iter()
            .filter(|file| file.name.eq_ignore_ascii_case(name))
            .min_by_key(|file| &*file.extension != "gparam");
        let read = || -> Result<Option<Gparam>> {
            let Some(file) = file else { return Ok(None) };
            let fs = project.files.fs();
            fs.exists(&file.path).then(|| crate::scene::lighting::load(project, file, options)).transpose()
        };
        let read = read().unwrap_or_else(|error| {
            tracing::error!("{name}: {error}");
            None
        });
        self.0.lock().entry(key).or_insert(read.map(Arc::new)).clone()
    }

    /// After files were saved
    pub fn clear(&self) {
        self.0.lock().clear();
    }
}

pub fn group<'a>(gparam: &'a Gparam, key: &str) -> Option<&'a Param> {
    gparam.params.iter().find(|group| group.key == key)
}

pub fn field<'a>(group: &'a Param, key: &str) -> Option<&'a Field> {
    group.fields.iter().find(|field| field.key == key)
}

/// `m10_00` of `m10_00_00_00`. Another map can be named in `GparamRefSettings`, and the open worlds of Elden Ring have one for all.
pub fn area(project: &Project, map: &str) -> Option<String> {
    let number = |at: usize| map.get(at..at + 2).filter(|text| text.bytes().all(|digit| digit.is_ascii_digit()));
    let row = [1, 4, 7, 10].map(number);
    let [Some(a), Some(b), Some(c), Some(d)] = row else { return map.get(..6).map(str::to_owned) };
    let row: i32 = format!("{a}{b}{c}{d}").parse().ok()?;
    let target = reference(project, row).filter(|target| *target >= 0).unwrap_or(row);
    let (a, b) = (target / 1_000_000, target / 10_000 % 100);
    let b = if matches!(a, 60 | 61) { 0 } else { b };
    Some(format!("m{a:02}_{b:02}"))
}

fn reference(project: &Project, row: i32) -> Option<i32> {
    let params = project.parts.get::<ParamBanks>().ok()?.primary.get("GparamRefSettings")?;
    let param = params.param();
    match param.value(params.rows_with_id(row).next()?, param.column("RefTargetMapId")?).ok()? {
        Cell::Text(_) | Cell::Bytes(_) => None,
        value => value.to_i32().ok(),
    }
}

/// The GPARAMs of the area of a map: `m10_00_0000` first, which is that of the map itself
pub struct AreaFiles<'a> {
    project: &'a ProjectModel,
    area: String,
}

impl<'a> AreaFiles<'a> {
    pub fn of(project: &'a Project, map: &str) -> Result<Option<Self>> {
        let model = project.parts.get::<ProjectModel>()?;
        Ok(area(project, map).map(|area| Self { project: model, area }))
    }

    pub fn default_file(&self) -> String {
        format!("{}_0000", self.area)
    }

    /// The file that the settings choose, or that of the map, for the weather that they choose
    pub fn chosen(&self, settings: &ViewportSettings) -> String {
        let chosen = &settings.Viewport_Map_Lighting_File;
        let file = match !chosen.is_empty() && has_file(self.project, chosen) {
            true => chosen.clone(),
            false => self.default_file(),
        };
        let weather = settings.Viewport_Map_Lighting_Weather;
        if (1..100).contains(&weather) && file.len() == 11 {
            if let Some(of_weather) = file.get(..9).map(|start| format!("{start}{weather:02}")) {
                if has_file(self.project, &of_weather) {
                    return of_weather;
                }
            }
        }
        file
    }

    /// All of them, with the plain ones before those of events and weather
    pub fn all(&self) -> Vec<String> {
        let start = format!("{}_", self.area).to_ascii_lowercase();
        let files = self.project.locator.list(FileKind::Gparams).iter();
        let mut names: Vec<_> = files.map(|file| (file.name.to_ascii_lowercase(), file.name.clone())).collect();
        names.retain(|(name, _)| name.starts_with(&start));
        names.sort_by(|(a, _), (b, _)| (a.len(), a).cmp(&(b.len(), b)));
        names.dedup_by(|(a, _), (b, _)| a == b);
        names.into_iter().map(|(_, name)| name).collect()
    }
}

pub fn has_file(project: &ProjectModel, name: &str) -> bool {
    project.locator.list(FileKind::Gparams).iter().any(|file| file.name.eq_ignore_ascii_case(name))
}

/// What Elden Ring lays over all maps in a weather, outdoors
pub fn weather_overlays(project: &ProjectModel, settings: &ViewportSettings) -> Vec<String> {
    crate::scene::lighting::overlays(
        settings.Viewport_Map_Lighting_Weather,
        settings.Viewport_Map_Lighting_Weather_Outdoor,
        |name| has_file(project, name),
    )
}

/// A value of a field, of any type
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// All numbers that fit are exact
    Number(f64),
    Bool(bool),
    Vector2(Vector2),
    Vector3(Vector3),
    Vector4(Vector4),
}

/// What a [`Reading`] can be taken as
pub trait FromReading: Sized {
    fn take(reading: Reading) -> Option<Self>;
}

impl FromReading for f32 {
    fn take(reading: Reading) -> Option<Self> {
        match reading {
            Reading::Number(number) => Some(number as f32),
            Reading::Bool(is_on) => Some(f32::from(u8::from(is_on))),
            _ => None,
        }
    }
}

impl FromReading for i32 {
    fn take(reading: Reading) -> Option<Self> {
        let number = match reading {
            Reading::Number(number) => number.round_ties_even(),
            Reading::Bool(is_on) => f64::from(u8::from(is_on)),
            _ => return None,
        };
        (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number).then_some(number as i32)
    }
}

impl FromReading for u32 {
    fn take(reading: Reading) -> Option<Self> {
        let number = match reading {
            Reading::Number(number) => number.round_ties_even(),
            Reading::Bool(is_on) => f64::from(u8::from(is_on)),
            _ => return None,
        };
        (0.0..=f64::from(u32::MAX)).contains(&number).then_some(number as u32)
    }
}

impl FromReading for bool {
    /// Some groups keep switches as numbers
    fn take(reading: Reading) -> Option<Self> {
        match reading {
            Reading::Number(number) => Some(number != 0.0),
            Reading::Bool(is_on) => Some(is_on),
            _ => None,
        }
    }
}

impl FromReading for Vector2 {
    fn take(reading: Reading) -> Option<Self> {
        match reading {
            Reading::Vector2(vector) => Some(vector),
            _ => None,
        }
    }
}

impl FromReading for Vector3 {
    fn take(reading: Reading) -> Option<Self> {
        match reading {
            Reading::Vector3(vector) => Some(vector),
            _ => None,
        }
    }
}

impl FromReading for Vector4 {
    /// A colour is one from 0 to 1
    fn take(reading: Reading) -> Option<Self> {
        match reading {
            Reading::Vector4(vector) => Some(vector),
            _ => None,
        }
    }
}

fn color(Color { r, g, b, a }: Color) -> Vector4 {
    let [x, y, z, w] = [r, g, b, a].map(|part| f32::from(part) / 255.0);
    Vector4 { x, y, z, w }
}

/// The two values around a time of day, and how far it is from the first to the second. The last one of a day goes on until the
/// first of the next.
fn around<T>(values: &[FieldValue<T>], id: i32, hours: f32) -> Option<(&FieldValue<T>, &FieldValue<T>, f32)> {
    let mut of_id: Vec<&FieldValue<T>> = values.iter().filter(|value| value.id == id).collect();
    of_id.sort_by(|a, b| a.time_of_day.total_cmp(&b.time_of_day));
    let (first, last) = (*of_id.first()?, *of_id.last()?);
    let within_a_day = |hours: f32| (hours % 24.0 + 24.0) % 24.0;
    let hours = within_a_day(hours);
    let previous = of_id.iter().rev().find(|value| value.time_of_day <= hours).copied().unwrap_or(last);
    let next = of_id.iter().find(|value| value.time_of_day > hours).copied().unwrap_or(first);
    let span = within_a_day(next.time_of_day - previous.time_of_day);
    if of_id.len() == 1 || span <= 0.0 {
        return Some((previous, previous, 0.0));
    }
    Some((previous, next, within_a_day(hours - previous.time_of_day) / span))
}

/// The numbers of the times before and after a time of day, and how far it is from the first to the second, for a number that names
/// something
pub fn keys_around(field: &Field, id: i32, hours: f32) -> Option<(i32, i32, f32)> {
    macro_rules! around {
        ($($kind:ident)*) => {
            match &field.values {
                $(FieldValues::$kind(values) => {
                    let (from, to, amount) = around(values, id, hours)?;
                    let [from, to] = [from, to].map(|key| i32::take(Reading::Number(key.value as f64)));
                    Some((from?, to?, amount))
                })*
                _ => None,
            }
        };
    }
    around!(Sbyte Short Int Long Byte Ushort Uint Ulong Float Double)
}

/// The value of a field for an ID at a time of day, between the two that are nearest to it. Whole numbers and switches don't change
/// until the next. `is_angle` takes the short way round for the second number of an angle. `None` without a value for the ID.
pub fn value_at(field: &Field, id: i32, hours: f32, is_angle: bool) -> Option<Reading> {
    macro_rules! number {
        ($values:expr) => {
            Reading::Number(around($values, id, hours)?.0.value as f64)
        };
    }
    Some(match &field.values {
        FieldValues::Sbyte(values) => number!(values),
        FieldValues::Short(values) => number!(values),
        FieldValues::Int(values) => number!(values),
        FieldValues::Long(values) => number!(values),
        FieldValues::Byte(values) => number!(values),
        FieldValues::Ushort(values) => number!(values),
        FieldValues::Uint(values) => number!(values),
        FieldValues::Ulong(values) => number!(values),
        FieldValues::Double(values) => number!(values),
        FieldValues::Bool(values) => Reading::Bool(around(values, id, hours)?.0.value),
        FieldValues::Float(values) => {
            let (a, b, amount) = around(values, id, hours)?;
            Reading::Number(f64::from(a.value + (b.value - a.value) * amount))
        }
        FieldValues::Vec2(values) => {
            let (FieldValue { value: a, .. }, FieldValue { value: b, .. }, amount) = around(values, id, hours)?;
            Reading::Vector2(match is_angle {
                true => {
                    let turn = b.y - a.y;
                    let turn = turn - (turn / std::f32::consts::TAU).round_ties_even() * std::f32::consts::TAU;
                    Vector2::new(a.x + (b.x - a.x) * amount, a.y + turn * amount)
                }
                false => a.lerp(*b, amount),
            })
        }
        FieldValues::Vec3(values) => {
            let (a, b, amount) = around(values, id, hours)?;
            Reading::Vector3(a.value.lerp(b.value, amount))
        }
        FieldValues::Vec4(values) => {
            let (a, b, amount) = around(values, id, hours)?;
            Reading::Vector4(a.value.lerp(b.value, amount))
        }
        FieldValues::Color(values) => {
            let (a, b, amount) = around(values, id, hours)?;
            Reading::Vector4(color(a.value).lerp(color(b.value), amount))
        }
        FieldValues::String(_) => return None,
    })
}
