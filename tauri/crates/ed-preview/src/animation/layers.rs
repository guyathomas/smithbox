//! Layers shared by Time Act playback and the behavior viewer. Read the
//! graph and decode each referenced clip on a worker. Only sample time,
//! blend and bone masks change on the presentation thread.
use sb_clip::pose_layers::{BehaviorLayerPlan, BehaviorPoseGraph, VariableOverrides};
use sb_containers::{Bnd4Reader, ReadOptions};
use sb_contract::{Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::animation::Layer;
use sb_resources::animation_data::{AnimationPackage, AnimationReader, BlendMode, Clip};
use std::collections::HashMap;
use std::sync::Arc;

/// Borrow a leaf name without the HKX or compression extension.
pub fn stem(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name).split('.').next().unwrap_or_default()
}

fn is_behavior(name: &str) -> bool {
    let path = format!("/{}", name.replace('\\', "/").to_ascii_lowercase());
    path.contains("/behaviors/") && path.contains(".hkx")
}

#[derive(Default)]
pub struct Graphs(Vec<BehaviorPoseGraph>);

impl Graphs {
    /// The character's own file takes precedence over a shared file such as c9997.hkx.
    pub fn read(cx: &TaskContext, project: &ProjectModel, options: ReadOptions, model: &str) -> Result<Self> {
        let reader = AnimationReader::new(project.descriptor.project_type, options)?;
        let path = VfsPath::new(&format!("/chr/{}.behbnd.dcx", model.to_ascii_lowercase()))?;
        let Some(bytes) = project.files.fs().try_read(&path)? else { return Ok(Self::default()) };
        let binder = Bnd4Reader::new(bytes.to_vec(), &options)?;
        let compendium = binder
            .files
            .iter()
            .find(|file| file.name.as_ref().is_some_and(|s| s.to_ascii_lowercase().contains(".compendium")));
        let compendium = match compendium {
            Some(file) => Some(reader.compendium(&binder.read_file(file)?)?),
            None => None,
        };
        let mut files = binder
            .files
            .iter()
            .filter_map(|file| {
                let name = file.name.as_deref()?;
                is_behavior(name).then_some((file, name))
            })
            .collect::<Vec<_>>();
        files.sort_by_key(|(_, name)| !stem(name).eq_ignore_ascii_case(model));
        let mut graphs = vec![];
        for (file, name) in files {
            cx.check()?;
            let read = || -> Result<BehaviorPoseGraph> {
                let data = binder.read_file(file)?;
                let doc = reader.document(&data, compendium.as_ref())?;
                let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
                Ok(BehaviorPoseGraph::new(&doc, leaf))
            };
            match read() {
                Ok(graph) => graphs.push(graph),
                Err(error) => tracing::warn!("Couldn't load behavior {name} of {model}: {error}"),
            }
        }
        Ok(Self(graphs))
    }

    pub fn evaluate(
        &self,
        package: &AnimationPackage,
        name: &str,
        variables: &VariableOverrides,
    ) -> Option<Evaluation> {
        self.0.iter().find_map(|graph| {
            let plan = graph.build(stem(name), variables)?;
            Some(Evaluation::new(graph.file_name(), plan, package))
        })
    }
}

pub struct Evaluation {
    pub source: String,
    pub plan: BehaviorLayerPlan,
    clips: Vec<Option<Arc<Clip>>>,
}

impl Evaluation {
    pub fn new(source: &str, plan: BehaviorLayerPlan, package: &AnimationPackage) -> Self {
        let mut entries = HashMap::new();
        for (index, entry) in package.animations().iter().enumerate() {
            entries.entry(stem(&entry.name).to_ascii_lowercase()).or_insert(index);
        }
        let clips = plan
            .layers
            .iter()
            .map(|layer| {
                let index = entries.get(&layer.animation_name.to_ascii_lowercase())?;
                package.clip(*index)
            })
            .collect();
        Self { source: source.to_owned(), plan, clips }
    }

    pub fn clip(&self, index: usize) -> Option<&Arc<Clip>> {
        self.clips.get(index)?.as_ref()
    }

    pub fn append(&self, time: f32, layers: &mut Vec<Layer>) {
        for (layer, clip) in self.plan.layers.iter().zip(&self.clips) {
            let Some(clip) = clip.as_ref().filter(|c| c.duration > 0.) else { continue };
            let additive = clip.blend_mode != BlendMode::Normal;
            let weight = layer.effective_weight(additive);
            if weight <= 0. {
                continue;
            }
            let at = if layer.looping { time % clip.duration } else { time.min(clip.duration) };
            layers.push(Layer {
                clip: clip.clone(),
                time: at,
                weight,
                additive,
                bone_weights: layer.bone_weights.clone(),
                underlay: layer.underlay,
            });
        }
    }
}

#[test]
fn behavior_files_are_found_in_either_path_spelling() {
    assert_eq!(stem(r"N:\chr\Behaviors\c0000.hkx.dcx"), "c0000");
    assert!(is_behavior(r"N:\chr\Behaviors\c0000.hkx.dcx"));
    assert!(is_behavior("behaviors/c9997.HKX"));
    assert!(!is_behavior("animations/a000_000000.hkx"));
}
