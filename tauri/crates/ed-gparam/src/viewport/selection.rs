//! Read unsaved lighting documents under the project lock. Re-use the
//! converted fields while scrubbing hours or switching between map tiles.
use std::{collections::HashMap, sync::Arc};

use ed_map::scene::{gparam, lighting::Parameters, rendering};
use sb_contract::{DocId, Project, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_scripts::Gparam;
use sb_settings::Settings;

use crate::{
    gparam_core::{list, GparamFiles},
    ui::GparamViews,
};

type Maps = Arc<Vec<(String, String)>>;

#[derive(Default)]
pub(super) struct Cache {
    docs: HashMap<DocId, (u64, Arc<Gparam>)>,
    params: Arc<Parameters>,
    maps: Option<(u32, Maps)>,
    known: HashMap<String, Option<String>>,
}

#[derive(PartialEq)]
pub(super) struct Selection {
    pub file: Option<String>,
    pub hours: f32,
    pub docs: Vec<(DocId, u64)>,
    pub revision: u64,
    weather: i32,
    outdoor: bool,
    auto: bool,
    assets: bool,
}

fn followed(mut times: impl Iterator<Item = f32>, selected: Option<f32>) -> Option<f32> {
    let selected = selected.filter(|v| v.is_finite())?;
    let first = times.next()?;
    times.any(|v| v != first).then_some(selected)
}

impl Selection {
    pub fn of(p: &Project, view: u32, settings: &Settings) -> Result<Self> {
        let view = p.parts.get::<GparamViews>()?.get(view)?;
        let shown = view.shown(p)?;
        let file = shown.doc.map(|d| d.file.name.clone()).or_else(|| {
            let path = view.file()?;
            Some(list(p).ok()?.iter().find(|f| f.path == *path)?.name.clone())
        });
        let followed_hours = || {
            let options = &settings.gparam_editor;
            if !options.GparamEditor_Viewport_Follow_Value_Time {
                return None;
            }
            let doc = shown.doc?;
            let (field, _) = shown.field?;
            let row = *view.rows(&shown).first()?;
            followed(doc.rows(field).map(|(_, value)| value.time_of_day), doc.row(row).map(|v| v.time_of_day))
        };
        let hours = followed_hours().unwrap_or(settings.viewport.Viewport_Map_Lighting_Hours);
        let hours = if hours.is_finite() { hours } else { 12. };
        let docs = p
            .parts
            .get::<GparamFiles>()?
            .docs()
            // Bloodborne's loose GPARAM and its binder can share a stem. The lighting bank
            // uses the stem as its key, so the selected path must decide which copy wins.
            // Its document ID also makes the two selections distinct in the frame cache.
            .filter(|doc| {
                view.file() == Some(&doc.file.path)
                    || file.as_ref().is_none_or(|name| !doc.file.name.eq_ignore_ascii_case(name))
            })
            .filter_map(|doc| Some((doc.id, u64::from(p.documents().version(doc.id)?))))
            .collect();
        Ok(Self {
            file,
            hours,
            docs,
            revision: rendering::revision(p),
            weather: settings.viewport.Viewport_Map_Lighting_Weather,
            outdoor: settings.viewport.Viewport_Map_Lighting_Weather_Outdoor,
            auto: settings.gparam_editor.GparamEditor_Viewport_Auto_Load_Map,
            assets: settings.gparam_editor.GparamEditor_Viewport_Load_Assets,
        })
    }
}

pub(super) struct Input {
    pub selection: Selection,
    pub params: Arc<Parameters>,
    pub overrides: Vec<(String, Arc<Gparam>)>,
    pub settings: Arc<Settings>,
    pub file_map: Option<String>,
    pub maps: Maps,
}

impl Input {
    pub fn of(p: &Project, view: u32, cache: &mut Cache) -> Result<Self> {
        let settings = p.shared.get::<Settings>();
        let selection = Selection::of(p, view, &settings)?;
        if !gparam::params_current(&cache.params, p) {
            cache.params = Arc::new(Parameters::of(p));
            cache.known.clear();
        }
        let params = cache.params.clone();
        let files = p.parts.get::<GparamFiles>()?;
        cache.docs.retain(|doc, _| files.doc(*doc).is_some());
        let overrides = selection
            .docs
            .iter()
            .filter_map(|&(id, version)| {
                let doc = files.doc(id)?;
                let cached = cache.docs.entry(id).or_insert_with(|| (version, Arc::new(doc.to_gparam())));
                if cached.0 != version {
                    *cached = (version, Arc::new(doc.to_gparam()));
                }
                Some((doc.file.name.clone(), cached.1.clone()))
            })
            .collect();
        let revision = p.parts.get::<ProjectModel>()?.files.status_version();
        if cache.maps.as_ref().is_none_or(|(prior, _)| *prior != revision) {
            cache.maps = Some((revision, Arc::new(gparam::list(p)?)));
            cache.known.clear();
        }
        let maps = cache.maps.as_ref().expect("populated map list").1.clone();
        let file_map = selection.file.as_deref().and_then(|file| {
            cache.known.entry(file.to_owned()).or_insert_with(|| gparam::for_file(file, &maps, &params)).clone()
        });
        Ok(Self { selection, params, overrides, settings, file_map, maps })
    }
}

#[test]
fn follow_only_when_the_field_has_different_times() {
    for (times, chosen, result) in [
        (vec![3., 3.], Some(3.), None),
        (vec![0., 8., 16.], None, None),
        (vec![0., 8., 16.], Some(8.), Some(8.)),
        (vec![8., 8., 16.], Some(8.), Some(8.)),
        (vec![8., 8., 16.], Some(f32::NAN), None),
    ] {
        assert_eq!(followed(times.into_iter(), chosen), result);
    }
}
