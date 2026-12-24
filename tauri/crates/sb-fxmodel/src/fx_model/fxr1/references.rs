//! The number of the effect itself, and those of the effects that it calls.

use super::Fxr1Effect;
use sb_fx::ffxdlse::FfxGame;
use sb_fx::fxr1::{Fxr1, Node, ObjectId};

pub(super) fn id(file: &Fxr1) -> Option<i32> {
    match file.nodes.get(file.root?)? {
        Node::EffectCreateNode133 { effect_id, .. } | Node::EffectCreateNode134 { effect_id, .. } => Some(*effect_id),
        _ => None,
    }
}

/// Sets the id of an effect, and of those that it lists.
pub(super) fn set_id(file: &mut Fxr1, id: i32) {
    let Some(root) = file.root.and_then(|root| file.nodes.get_mut(root)) else { return };
    match root {
        Node::EffectCreateNode133 { effect_id, .. } => *effect_id = id,
        Node::EffectCreateNode134 { effect_id, nodes, .. } => {
            *effect_id = id;
            for node in nodes.clone().into_iter().flatten() {
                if let Some(Node::EffectCreateNode133 { effect_id, .. }) = file.nodes.get_mut(node) {
                    *effect_id = id;
                }
            }
        }
        _ => {}
    }
}

impl Fxr1Effect {
    /// Makes every call to an effect one to another effect, and gives how many there were.
    pub fn retarget_calls(&mut self, from: i32, to: i32) -> usize {
        let mut count = 0;
        for object in self.file.root.map_or(Vec::new(), |root| self.file.walk(ObjectId::Node(root))) {
            let ObjectId::Node(id) = object else { continue };
            if let Some(Node::EffectCallNode { effect_id, .. }) = self.file.nodes.get_mut(id) {
                if *effect_id == from {
                    *effect_id = to;
                    count += 1;
                }
            }
        }
        count
    }

    /// What kind of file it is. One can only take the place of another of the same kind.
    pub fn signature(&self) -> &'static str {
        match (self.file.version, self.file.wide) {
            (2, _) => "FXR v2",
            (_, true) => "FXR v1 64-bit",
            (_, false) => "FXR v1 32-bit",
        }
    }

    /// The name of an effect's file in a game, without the extension.
    pub fn file_stem(game: FfxGame, id: i32) -> String {
        let width = if game == FfxGame::BB { 9 } else { 7 };
        format!("f{:0>width$}", id.to_string())
    }
}
