use super::probe::DepthReader;
use super::Probe;
use crate::gpu_core::PipelineError;
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{SceneDraw, ScenePass};

/// Finds out which points of a view are hidden by what is opaque, for the icons over the picture
pub struct PointDepth {
    reader: DepthReader,
    probe: PointProbe,
}

/// Tells for each point whether it is visible
pub type PointProbe = Probe<Vec<ScreenPoint>, Vec<bool>>;

/// It is visible if it is at one of 5 places: at itself, or `radius` pixels to a side, above or below. So an icon that is only partly
/// hidden stays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenPoint {
    /// From the top left, from 0 to 1 over the picture
    pub at: [f32; 2],
    /// As the [projection](crate::scene_pipeline::FrameInput::view) gives it, with 1 as the nearest
    pub depth: f32,
    pub radius: f32,
}

impl PointDepth {
    /// Points after so many get no answer
    pub const MAX_POINTS: usize = 4096;

    pub fn new(resources: &SceneResources) -> Result<(Self, PointProbe), PipelineError> {
        let probe = Probe::new();
        Ok((Self { reader: DepthReader::new(resources, "PointDepth")?, probe: probe.clone() }, probe))
    }
}

impl ScenePass for PointDepth {
    fn name(&self) -> &'static str {
        "points in the depth"
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        let Some(depth) = draw.target.depth_copy() else { return };
        let Some(asked) = self.probe.take() else { return };
        let points = &asked.question[..asked.question.len().min(Self::MAX_POINTS)];
        if points.is_empty() {
            // Whoever asked may be gone
            let _ = asked.answer.send(Vec::new());
            return;
        }
        let numbers = points.iter().flat_map(|point| [point.at[0], point.at[1], point.depth, point.radius]);
        let bytes: Vec<u8> = numbers.flat_map(f32::to_le_bytes).collect();
        let (count, answer) = (points.len(), asked.answer);
        self.reader.read(draw, depth, &bytes, count, [count as u32, 1, 1], move |found| {
            let _ = answer.send(found.into_iter().map(|visible| visible != 0).collect());
        });
    }
}
