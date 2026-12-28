//! Project GPARAM catalogue and cached reads. The GPARAM editor can substitute unsaved
//! documents for this viewport without changing the project or any other viewport.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sb_containers::{Bnd4, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel};
use sb_render::debug_primitives::FogVolumeSettings;
use sb_render::scene_pipeline::{ColorGradingLuts, LightingProfile};
use sb_scripts::Gparam;
use sb_settings::Settings;

use super::reader::Entry;
use super::{fog, Options, Parameters, Resolved};

#[derive(Default)]
struct Names(BTreeMap<String, FileEntry>);

impl Names {
    fn scan(model: &ProjectModel) -> Self {
        let mut names = Self::default();
        // Bloodborne can have both the loose file and a binder. Prefer the loose one.
        for entry in model.locator.list(FileKind::Gparams) {
            let name = entry.name.to_ascii_lowercase();
            if !names.0.contains_key(&name) || &*entry.extension == "gparam" {
                names.0.insert(name, entry.clone());
            }
        }
        names
    }
}

pub struct Bank {
    project: ProjectModel,
    options: ReadOptions,
    names: Names,
    files: BTreeMap<String, Option<Arc<Gparam>>>,
    overrides: BTreeMap<String, Arc<Gparam>>,
    luts: Option<Option<Arc<ColorGradingLuts>>>,
}

pub(crate) fn load(model: &ProjectModel, file: &FileEntry, options: &ReadOptions) -> Result<Gparam> {
    let data = model.files.fs().read(&file.path)?;
    if &*file.extension != "gparambnd" {
        return Ok(sb_containers::read_file_with(&data, options)?.0);
    }
    let (binder, _) = sb_containers::read_file_with::<Bnd4>(&data, options)?;
    let member = binder
        .files
        .iter()
        .filter_map(|f| {
            let leaf = f.name.as_ref()?.rsplit(['/', '\\']).next()?;
            let (stem, extension) = leaf.rsplit_once('.').unwrap_or((leaf, ""));
            stem.eq_ignore_ascii_case(&file.name).then_some((!extension.eq_ignore_ascii_case("gparam"), f))
        })
        .min_by_key(|&(other, _)| other)
        .ok_or_else(|| AppError::not_found("No matching GPARAM in binder"))?;
    Ok(sb_containers::read_file_with(&member.1.bytes, options)?.0)
}

impl Bank {
    pub fn new(project: &ProjectModel, settings: &Settings) -> Result<Self> {
        let options = read_options(containers_game(project.descriptor.project_type)?, settings);
        Ok(Self {
            project: project.clone(),
            options,
            names: Names::scan(project),
            files: BTreeMap::new(),
            overrides: BTreeMap::new(),
            luts: None,
        })
    }

    pub fn game(&self) -> ProjectType {
        self.project.descriptor.project_type
    }

    pub fn set_overrides(&mut self, entries: impl IntoIterator<Item = (String, Arc<Gparam>)>) {
        self.overrides = entries.into_iter().map(|(name, file)| (name.to_ascii_lowercase(), file)).collect();
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.0.keys().map(String::as_str)
    }

    pub fn area_files(&self, area: &str) -> Vec<String> {
        let prefix = format!("{}_", area.to_ascii_lowercase());
        let mut result: Vec<_> = self.names().filter(|file| file.starts_with(&prefix)).map(str::to_string).collect();
        result.sort_by_key(|s| s.len());
        result
    }

    pub fn weathers(&self, area: &str) -> BTreeSet<i32> {
        let own = self.area_files(area).into_iter().filter_map(|name| {
            if name.len() != 11 {
                return None;
            }
            name.get(9..)?.parse::<i32>().ok()
        });
        let outside = self.names().filter_map(|name| {
            let rest = name.strip_prefix("m00_00_")?.strip_suffix("_weatheroutdoor")?;
            rest.get(..4)?.parse::<i32>().ok()
        });
        own.chain(outside).filter(|&n| n > 0).collect()
    }

    pub fn has(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        self.names.0.contains_key(&name) || self.overrides.contains_key(&name)
    }

    pub fn sub_file(&self, area: &str, sub: i32) -> Option<String> {
        let name = format!("{area}_{:02}00", sub.max(0));
        (sub <= 99 && self.has(&name)).then_some(name)
    }

    pub fn choose(&self, area: &str, options: &Options) -> String {
        let file = if !options.file.is_empty() && self.has(&options.file) {
            options.file.to_ascii_lowercase()
        } else {
            format!("{area}_0000")
        };
        if (1..100).contains(&options.weather) && file.len() == 11 {
            if let Some(head) = file.get(..9) {
                let candidate = format!("{head}{:02}", options.weather);
                if self.has(&candidate) {
                    return candidate;
                }
            }
        }
        file
    }

    pub fn overlays(&self, options: &Options) -> Vec<String> {
        overlays(options.weather, options.outdoor, |name| self.has(name))
    }

    pub fn area_for_view<'a>(
        &self,
        params: &Parameters,
        maps: impl Iterator<Item = &'a str>,
        options: &Options,
    ) -> Option<(String, String)> {
        let mut maps: Vec<_> = maps.filter_map(|name| Some((name.to_string(), params.area(name)?))).collect();
        maps.sort_by_cached_key(|(map, _)| map.to_ascii_lowercase());
        maps.iter().find(|(_, area)| self.has(&format!("{area}_0000"))).cloned().or_else(|| {
            if self.has(&options.file) {
                maps.into_iter().next()
            } else {
                None
            }
        })
    }

    fn file(&mut self, name: &str) -> Option<Arc<Gparam>> {
        let key = name.to_ascii_lowercase();
        if let Some(file) = self.overrides.get(&key) {
            return Some(file.clone());
        }
        let entry = self.names.0.get(&key)?;
        self.files
            .entry(key)
            .or_insert_with(|| match load(&self.project, entry, &self.options) {
                Ok(value) => Some(Arc::new(value)),
                Err(error) => {
                    // A sparse install can still list the complete game archive catalogue.
                    // Keep parse failures visible without warning on every absent fallback.
                    if self.project.files.fs().exists(&entry.path) {
                        tracing::warn!("Couldn't read lighting {}: {error}", entry.path.as_str());
                    }
                    None
                }
            })
            .clone()
    }

    fn chain(&mut self, names: impl IntoIterator<Item = String>) -> Vec<Entry> {
        let mut seen = BTreeSet::new();
        names
            .into_iter()
            .filter(|name| seen.insert(name.to_ascii_lowercase()))
            .filter_map(|name| Some(Entry { file: self.file(&name)?, name }))
            .collect()
    }

    /// The selected map file and both light sets, including any active weather overlays.
    pub fn resolve(&mut self, area: &str, options: &Options, params: &Parameters) -> Resolved {
        let file = self.choose(area, options);
        self.resolve_file(area, file, options, params)
    }

    /// As in the GPARAM preview. The named file already includes a weather suffix, if wanted.
    pub fn resolve_file(&mut self, area: &str, file: String, options: &Options, params: &Parameters) -> Resolved {
        let game = self.game();
        let profile = LightingProfile::of(game);
        let mut names = self.overlays(options);
        names.push(file.clone());
        names.extend(profile.shared_files.iter().map(|s| s.to_string()));
        let files = self.chain(names);
        let mut result = Resolved::read(game, &files, options.hours, params.wetness(options.weather));
        let area = file.get(..6).filter(|_| file.starts_with(['m', 'M'])).unwrap_or(area);
        let luts = self.luts.get_or_insert_with(|| ColorGradingLuts::load(&self.project, &self.options));
        if let Some(luts) = luts {
            let grade = &result.light.post_effects.color_grading;
            result.light.grading = luts.resolve(area, grade, profile.lut_own_area_only);
            if let Some(models) = &mut result.light.models {
                models.grading = result.light.grading.clone();
            }
        }
        result.file = file;
        result
    }

    pub fn fog(&mut self, area: &str, ids: &BTreeSet<i32>, options: &Options) -> BTreeMap<i32, FogVolumeSettings> {
        let mut names = if options.enabled { self.overlays(options) } else { vec![] };
        if options.enabled {
            names.push(self.choose(area, options));
        }
        names.extend([format!("{area}_0000"), "mapbase".to_owned(), "default".to_owned()]);
        names.extend(self.area_files(area));
        let chain = self.chain(names);
        ids.iter().map(|&id| (id, fog::read(&chain, id, options.hours))).collect()
    }
}

pub(crate) fn overlays(weather: i32, outdoor: bool, has: impl Fn(&str) -> bool) -> Vec<String> {
    if !outdoor || weather <= 0 {
        return vec![];
    }
    let mut names = Vec::new();
    let outdoor = format!("m00_00_{weather:04}_weatheroutdoor");
    if has(&outdoor) {
        names.push(outdoor);
    }
    let base = format!("m00_00_{weather:04}_weatherbase");
    if has(&base) {
        names.push(base);
    } else if has("m00_00_0000_weatherbase") {
        names.push("m00_00_0000_weatherbase".into());
    }
    names
}

#[test]
fn outdoor_weather_prefers_its_own_baseline_and_falls_back_to_clear() {
    assert_eq!(overlays(14, true, |_| true), ["m00_00_0014_weatheroutdoor", "m00_00_0014_weatherbase"]);
    assert_eq!(
        overlays(14, true, |name| !name.ends_with("0014_weatherbase")),
        ["m00_00_0014_weatheroutdoor", "m00_00_0000_weatherbase"]
    );
    assert!(overlays(14, false, |_| true).is_empty());
    assert!(overlays(0, true, |_| true).is_empty());
}
