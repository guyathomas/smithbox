use wgpu::{CommandEncoder, TextureFormat, TextureUsages, TextureView};

use super::target::texture;
use super::{Addition, Frame, PostDraw, PostKind, PostPass, SceneTarget, SCENE_FORMATS};
use crate::scene_core::SceneResources;

/// What the effects draw to: linear light, as in the scene
pub const POST_FORMAT: TextureFormat = SCENE_FORMATS[0];

/// As many as `ToneMap.wgsl` has textures for
pub(super) const MAX_ADDITIONS: usize = 2;

/// The effects over the whole picture, in order. Each reads what the one before made and writes to the other of two
/// textures, which are only there once one is needed.
#[derive(Default)]
pub struct PostChain {
    pub(super) ran: Vec<&'static str>,
    passes: Vec<Box<dyn PostPass>>,
    textures: Option<([u32; 2], [TextureView; 2])>,
}

/// What the effects made of a picture
pub(super) struct Finished {
    pub picture: TextureView,
    /// At most [`MAX_ADDITIONS`]
    pub additions: Vec<Addition>,
}

/// What a pass is given to write to
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The other one of the two textures
    Writes,
    /// Nothing
    Reads,
}

impl PostChain {
    pub fn add(&mut self, pass: Box<dyn PostPass>) {
        self.passes.push(pass);
    }

    /// Whether the camera has to be moved by parts of a pixel
    pub(super) fn needs_jitter(&self, frame: &Frame) -> bool {
        self.passes.iter().any(|pass| pass.needs_jitter() && runs(&**pass, frame))
    }

    pub(super) fn run(
        &mut self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        frame: &Frame,
        target: &SceneTarget,
    ) -> Finished {
        self.ran.clear();
        self.passes.iter_mut().for_each(|pass| pass.begin_frame());
        let mut finished = Finished { picture: target.color().clone(), additions: Vec::new() };
        let mut active: Vec<_> = self.passes.iter_mut().filter(|pass| runs(&***pass, frame)).collect();
        let kinds: Vec<PostKind> = active.iter().map(|pass| pass.kind()).collect();
        let mut next = 0;
        for (number, pass) in active.iter_mut().enumerate() {
            if !pass.prepare(resources, frame) {
                continue;
            }
            let step = step(&kinds, number, finished.additions.len());
            let destination = match step {
                Step::Reads => None,
                Step::Writes => {
                    let Some(textures) = textures(&mut self.textures, resources, target.size) else { continue };
                    Some(&textures[next])
                }
            };
            let source = &finished.picture;
            let addition = pass.run(&mut PostDraw { encoder, resources, frame, target, source, destination });
            self.ran.push(pass.name());
            match destination {
                Some(destination) => {
                    finished.picture = destination.clone();
                    next ^= 1;
                }
                None => finished.additions.extend(addition.filter(|_| kinds[number] == PostKind::Adds)),
            }
        }
        finished
    }
}

fn runs(pass: &dyn PostPass, frame: &Frame) -> bool {
    (frame.features.post_effects || pass.is_debug_view()) && pass.is_active(frame)
}

/// `added` is how many additions there are already
fn step(kinds: &[PostKind], number: usize, added: usize) -> Step {
    let is_rewritten = || kinds[number..].contains(&PostKind::Rewrites);
    match kinds[number] {
        PostKind::Measures => Step::Reads,
        PostKind::Adds if added < MAX_ADDITIONS && !is_rewritten() => Step::Reads,
        _ => Step::Writes,
    }
}

/// `None` without memory for them. The effect is then left out.
fn textures<'a>(
    textures: &'a mut Option<([u32; 2], [TextureView; 2])>,
    resources: &SceneResources,
    size: [u32; 2],
) -> Option<&'a [TextureView; 2]> {
    if textures.as_ref().is_none_or(|(of, _)| *of != size) {
        *textures = None;
        let usage = TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::STORAGE_BINDING
            | TextureUsages::COPY_SRC;
        let make = || texture(&resources.gpu, "effects", size, POST_FORMAT, usage);
        *textures = Some((size, [make()?, make()?]));
    }
    textures.as_ref().map(|(_, textures)| textures)
}
