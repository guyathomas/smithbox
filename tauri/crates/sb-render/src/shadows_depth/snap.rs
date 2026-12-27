use std::collections::HashSet;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use sb_io::{Vector3, Vector4};
use sb_settings::RenderFilter;
use sb_viewport::BoundingBox;
use wgpu::TextureView;

use super::probe::{Asked, DepthReader};
use super::straight_view::{axes, begin, make_map, StraightView};
use super::Probe;
use crate::gpu_core::Gpu;
use crate::scene_core::{DrawList, Part, RenderScene, SceneResources, SelectableId};
use crate::scene_pipeline::{
    record, Frame, LightingBuffer, PipelineError, Record, SceneDraw, ScenePass, ViewGroup, ViewLayout, ViewTextures,
};

/// Finds the nearest surface for groups of objects in a direction, for putting them on the floor or against a wall. It draws what is
/// ahead of them into a small map of the depth and looks for the nearest in the rectangle of each group. As in the C#, a group finds nothing
/// if something is right behind it that others are to be put on: only that is in the map.
pub struct SnapDepth {
    gpu: Arc<Gpu>,
    reader: DepthReader,
    probe: SnapProbe,
    list: DrawList,
    group: ViewGroup,
    /// Made with the first request
    map: Option<TextureView>,
    /// What this frame draws
    search: Option<(Search, Sender<Planes>)>,
}

/// Tells for each group where the surface is along the direction: its dot product with it, for a direction of length 1. `None` if there
/// is none.
pub type SnapProbe = Probe<SnapRequest, Planes>;
type Planes = Vec<Option<f32>>;

/// What is asked of a [`SnapDepth`]
#[derive(Debug, Clone, PartialEq)]
pub struct SnapRequest {
    /// Of any length
    pub direction: Vector3,
    /// How far the surface may be from the side of a group that is ahead
    pub max_distance: f32,
    /// What is moved as one, up to [`SnapDepth::MAX_GROUPS`]
    pub groups: Vec<BoundingBox>,
    /// What isn't a surface, such as the groups themselves
    pub excluded: HashSet<SelectableId>,
    /// The models that are shown
    pub meshes: bool,
    /// The collision, whether it is shown or not
    pub collision: bool,
}

/// How far a box reaches from its middle in a direction
pub fn reach(bounds: &BoundingBox, direction: Vector3) -> f32 {
    ((bounds.max - bounds.min) * 0.5).dot(direction.abs())
}

record! {
    /// `snapGroup` in `SnapDepth.wgsl`
    pub struct SnapGroup {
        /// The first texel and the one after the last, x and y of each
        pub texels: [u32; 4],
        /// x: the largest depth that counts, which is that of the middle of the group
        pub limit: Vector4,
    }
}

/// How the map is drawn for a request, and what its depths mean
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Search {
    pub view: StraightView,
    pub groups: Vec<SnapGroup>,
    /// How many were asked for
    count: usize,
    /// Where the map begins along the direction, and how many metres it is deep
    pub near: f32,
    pub range: f32,
}

impl Search {
    /// `None` if there is nothing to find
    pub fn new(request: &SnapRequest) -> Option<Self> {
        let groups = &request.groups[..request.groups.len().min(SnapDepth::MAX_GROUPS)];
        if groups.is_empty() || request.direction.length_squared() < 1e-8 {
            return None;
        }
        let ahead = request.direction.normalize();
        let axes = axes(ahead, if ahead.y.abs() > 0.9 { Vector3::UNIT_Z } else { Vector3::UNIT_Y });
        let [right, up, _] = axes;

        // What all of them cover, from the middle of the nearest to where the farthest may go
        let across = |axis: Vector3| {
            let places = groups.iter().flat_map(corners).map(|corner| axis.dot(corner));
            let (min, max) = places.fold((f32::MAX, f32::MIN), |(min, max), at| (min.min(at), max.max(at)));
            // With a little more, so that the texels at the edge are in the map
            ((min + max) * 0.5, ((max - min) * 0.5 * 1.02).max(0.01))
        };
        let ((middle_x, half_x), (middle_y, half_y)) = (across(right), across(up));
        let middles = || groups.iter().map(|group| ahead.dot(group.center()));
        let near = middles().fold(f32::MAX, f32::min);
        let ends = middles().zip(groups).map(|(middle, group)| middle + reach(group, ahead) + request.max_distance);
        let range = (ends.fold(near, f32::max) - near).max(0.01);
        let center = right * middle_x + up * middle_y + ahead * near;
        let view = StraightView::new(axes, center, [half_x, half_y], 0.0, range);

        let lookup = view.lookup();
        let size = SnapDepth::SIZE;
        let records = middles().zip(groups).map(|(middle, group)| {
            let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
            for corner in corners(group) {
                let at = corner.transform(&lookup);
                for (axis, at) in [at.x, at.y].into_iter().enumerate() {
                    let texel = (at * 0.5 + 0.5) * size as f32;
                    (min[axis], max[axis]) = (min[axis].min(texel), max[axis].max(texel));
                }
            }
            let first = min.map(|at| (at.floor().max(0.0) as u32).min(size - 1));
            // At least one, for a point or a side that is seen from its edge
            let [x, y] = [0, 1].map(|axis| (max[axis].ceil().max(0.0) as u32).min(size).max(first[axis] + 1));
            let limit = Vector4::new(1.0 - (middle - near) / range, 0.0, 0.0, 0.0);
            SnapGroup { texels: [first[0], first[1], x, y], limit }
        });
        Some(Self { groups: records.collect(), view, count: request.groups.len(), near, range })
    }

    /// Where the surfaces are along the direction, by the bits of their depths. 0 is none.
    pub fn planes(&self, found: &[u32]) -> Planes {
        let plane = |bits: u32| (bits != 0).then(|| self.near + (1.0 - f32::from_bits(bits)) * self.range);
        let mut planes: Vec<_> = found.iter().copied().map(plane).collect();
        planes.resize(self.count, None);
        planes
    }
}

fn corners(bounds: &BoundingBox) -> impl Iterator<Item = Vector3> + use<> {
    let BoundingBox { min, max } = *bounds;
    (0..8).map(move |corner| {
        let pick = |bit: u32, min: f32, max: f32| if corner & bit == 0 { min } else { max };
        Vector3::new(pick(1, min.x, max.x), pick(2, min.y, max.y), pick(4, min.z, max.z))
    })
}

impl SnapDepth {
    pub(super) const SIZE: u32 = 512;
    /// Groups after so many get no answer
    pub const MAX_GROUPS: usize = 256;

    /// `lighting` is that of the [pipeline](crate::scene_pipeline::ScenePipeline::lighting).
    pub fn new(
        resources: &SceneResources,
        layout: &ViewLayout,
        lighting: &LightingBuffer,
    ) -> Result<(Self, SnapProbe), PipelineError> {
        let gpu = &resources.gpu;
        let probe = Probe::new();
        let pass = Self {
            gpu: gpu.clone(),
            reader: DepthReader::new(resources, "SnapDepth")?,
            probe: probe.clone(),
            list: DrawList::new(gpu),
            group: ViewGroup::new(layout, lighting)?,
            map: None,
            search: None,
        };
        Ok((pass, probe))
    }
}

impl ScenePass for SnapDepth {
    fn name(&self) -> &'static str {
        "snapping"
    }

    fn prepare(&mut self, _frame: &mut Frame, scene: &RenderScene, _textures: &mut ViewTextures) {
        self.search = None;
        let Some(Asked { question, answer }) = self.probe.take() else { return };
        let mut filter = RenderFilter(if question.meshes { scene.filter.0 & !RenderFilter::Collision.0 } else { 0 });
        if question.collision {
            filter.0 |= RenderFilter::Collision.0;
        }
        let Some(search) = Search::new(&question) else {
            // Whoever asked may be gone
            let _ = answer.send(vec![None; question.groups.len()]);
            return;
        };
        if self.map.is_none() {
            self.map = make_map(&self.gpu, "map for snapping", Self::SIZE);
        }
        scene.list_depth_casters(&search.view.frustum(), filter, &question.excluded, &mut self.list);
        self.search = Some((search, answer));
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        let Some(((search, answer), map)) = self.search.take().zip(self.map.as_ref()) else { return };
        self.group.write(&self.gpu, &search.view.params(&draw.frame.params));
        {
            let mut pass = begin(draw.encoder, "snapping", map);
            pass.set_bind_group(0, self.group.group(), &[]);
            self.list.record(&mut pass, draw.groups, Part::All);
        }
        let mut bytes = Vec::with_capacity(search.groups.len() * SnapGroup::SIZE as usize);
        search.groups.iter().for_each(|group| group.write(&mut bytes));
        let count = search.groups.len();
        // A workgroup of 16 by 16 for each
        self.reader.read(draw, map, &bytes, count, [count as u32 * 16, 16, 1], move |found| {
            let _ = answer.send(search.planes(&found));
        });
    }
}
