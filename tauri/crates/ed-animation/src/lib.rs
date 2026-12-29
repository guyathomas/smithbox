//! The Animation Editor without its page: the clips of characters, objects and assets, which are edited as whole clips and with
//! keys that move bones.
//!
//! - [`fbx`]: clips to FBX files and back.
//! - [`names`]: the names and IDs of clips.
//! - [`bank`]: the open character with the work on its clips, every edit, and export into the anibnds.
//! - [`work`]: the files that keep the work of a project, so that keys can still be edited after an export.
//! - [`checks`]: what the time acts and behaviors say about a clip, such as whether gravity is off while it rises.
//! - [`keying`]: the bones and keys that are worked on, the timeline, the curves, and every change of a key.
//! - [`page`]: the lists, the operations on a whole clip, and the check before an export.
//! - [`retarget`]: characters of other projects and games to take clips from.
//! - [`tools`]: layers, constraints, root motion, several clips at once, poses and transitions.
//!
//! The edits themselves are in `sb-clip`. `docs/packages/havok-anim-session.md` has all commands and what a page needs to know.

pub mod bank;
pub mod checks;
pub mod fbx;
pub mod keying;
pub mod names;
pub mod page;
pub mod retarget;
pub mod tools;
pub mod viewport;
pub mod work;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-animation/bank", bank::register);
    r.module("ed-animation/checks", checks::register);
    r.module("ed-animation/retarget", retarget::register);
    r.module("ed-animation/page", page::register);
    r.module("ed-animation/keying", keying::register);
    r.module("ed-animation/tools", tools::register);
    r.module("ed-animation/fbx", fbx::register);
    r.module("ed-animation/viewport", viewport::register);
}
