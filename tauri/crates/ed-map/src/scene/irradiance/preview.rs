//! ViewportEnvironment uses a single representative map volume around the origin.
//! Prefer the positive-luminance group with the most complete set of bakes.
use std::collections::{BTreeMap, BTreeSet};

use sb_contract::{Result, TaskContext};
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_project::project_model::{containers_game, read_options, FileKind, ProjectModel};
use sb_render::lighting::LightVolumeTable;
use sb_render::viewport_host::Stage;
use sb_settings::Settings;

use super::{failed, Bake, Files, Options, Provider, Region, Volumes};

fn median(info: &BTreeMap<(i32, i32), Vector4>) -> Option<i32> {
    let mut by_id = BTreeMap::new();
    for (&(id, _), v) in info {
        let (total, count) = by_id.entry(id).or_insert((0.0f64, 0usize));
        *total += f64::from(v.w);
        *count += 1;
    }
    let most = by_id.values().filter(|(sum, _)| *sum > 0.).map(|(_, count)| *count).max();
    let mut candidates: Vec<_> = by_id
        .iter()
        .filter(|(_, (sum, count))| *sum > 0. && Some(*count) == most)
        .map(|(&id, (sum, count))| (id, sum / *count as f64))
        .collect();
    candidates.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    candidates.get(candidates.len() / 2).map(|&(id, _)| id).or_else(|| by_id.keys().next().copied())
}

pub(in crate::scene) fn maps(project: &ProjectModel) -> Vec<String> {
    project
        .locator
        .list(FileKind::IrradianceVolumes)
        .iter()
        .filter_map(|file| file.name.to_ascii_lowercase().strip_suffix("_high").map(str::to_owned))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[derive(Default)]
pub(in crate::scene) struct Choice {
    pub ids: Vec<i32>,
    pub median: Option<i32>,
    pub selected: Option<i32>,
    pub bakes: Option<(i32, i32, f32)>,
}

#[derive(Default)]
pub(in crate::scene) struct Preview {
    files: Option<(String, Files)>,
}

fn choose(files: &Files, options: &mut Options, requested: i32) -> Choice {
    let ids: Vec<_> = files.info.keys().map(|(id, _)| *id).collect::<BTreeSet<_>>().into_iter().collect();
    let median = median(&files.info);
    let selected = ids.contains(&requested).then_some(requested).or(median);
    let bakes = selected.and_then(|id| {
        if !files.info.contains_key(&(id, options.from)) {
            options.from = files.info.keys().find(|(n, _)| *n == id)?.1;
            options.to = -1;
            options.ratio = 0.0;
        }
        if !files.info.contains_key(&(id, options.to)) {
            options.to = -1;
            options.ratio = 0.0;
        }
        Some((options.from, options.to, options.ratio))
    });
    Choice { ids, median, selected, bakes }
}

impl Preview {
    pub fn prepare(
        &mut self,
        cx: &TaskContext,
        provider: Provider<'_>,
        map: &str,
        settings: &Settings,
        reload: bool,
    ) -> Result<(Choice, Option<Volumes>)> {
        let stage: &Stage = provider.stage;
        let project = provider.assets.resources.default_pool().project();
        let mut options = Options::of(stage.options.game, &settings.viewport);
        if !options.enabled {
            self.files = None;
            return Ok((Choice::default(), None));
        }
        if reload || self.files.as_ref().is_none_or(|(prior, _)| prior != map) {
            let read = read_options(containers_game(stage.options.game)?, settings);
            self.files = Some((map.to_owned(), Files::scan(project, map, &read)));
        }
        let files = &self.files.as_ref().unwrap().1;
        let choice = choose(files, &mut options, settings.viewport.Viewport_Environment_Volume);
        let Some(id) = choice.selected else { return Ok((choice, None)) };
        files.load(cx, provider, map, &options, reload)?;
        let Some(first) = Bake::of(provider, map, files, id, options.from) else { return Ok((choice, None)) };
        let second =
            (options.to >= 0 && options.ratio > 0.).then(|| Bake::of(provider, map, files, id, options.to)).flatten();
        let size = settings.viewport.Viewport_Environment_Volume_Size.max(1.0);
        let region = Region {
            id,
            world: Matrix4x4::from_scale(Vector3::splat(size))
                * Matrix4x4::from_translation(Vector3::new(0.0, -0.1 * size, 0.0)),
            priority: 0,
            fade: size * 0.1,
            diffuse: 1.0,
            specular: 1.0,
        };
        let Some(entry) = region.entry(options, &first, second.as_ref()) else { return Ok((choice, None)) };
        let table = LightVolumeTable::new(&stage.card.resources, 1).map_err(failed)?;
        table.write(&[entry.record], if first.luminance.w > 0.0 { 0.5 / first.luminance.w } else { 1.0 });
        let mut bakes = vec![first];
        bakes.extend(second);
        Ok((choice, Some(Volumes { table, _bakes: bakes, _grids: vec![] })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_light_among_most_complete_bakes_and_manual_fallback() {
        let mut files = Files::default();
        for (id, bake, luminance) in
            [(3, 0, 0.), (6, 1, 0.8), (7, 0, 4.), (7, 1, 2.), (8, 0, 0.1), (8, 1, 0.2), (9, 0, 1.), (9, 1, 1.)]
        {
            files.info.insert((id, bake), Vector4::new(0., 0., 0., luminance));
        }
        assert_eq!(median(&files.info), Some(9));
        let mut options = Options { enabled: true, all: false, from: 0, to: 1, ratio: 0.4 };
        let selected = choose(&files, &mut options, 6);
        assert_eq!(selected.bakes, Some((1, -1, 0.0)));
        assert_eq!(choose(&files, &mut options, 999).selected, Some(9));
        files.info.retain(|_, v| v.w == 0.);
        assert_eq!(median(&files.info), Some(3));
    }
}
