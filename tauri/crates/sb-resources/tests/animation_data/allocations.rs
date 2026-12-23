//! Posing a character every frame takes no memory.

use crate::models::rig;
use crate::{file, reader};
use sb_contract::ProjectType;
use sb_resources::animation_data::{ModelPose, PoseLayer};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: it hands everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        // SAFETY: the caller's promises are the same.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller's promises are the same.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn poses_do_not_allocate() {
    let scene = reader(ProjectType::DS3).scene(&file("poses.hkx.dcx"), None).unwrap();
    let skeleton = &scene[0].skeleton;
    let clips: Vec<_> = scene.iter().filter_map(|track| track.clip.clone()).map(Arc::new).collect();
    let layers: Vec<_> = clips
        .iter()
        .enumerate()
        .map(|(index, clip)| PoseLayer {
            clip: Arc::clone(clip),
            frame: 2.5,
            weight: 0.5,
            additive: index % 2 == 0,
            bone_weights: Some([1.0; 9].into()),
            underlay: index == 1,
        })
        .collect();
    let mut pose = ModelPose::new(Arc::new(rig("0_20014", ProjectType::ER, "c20014").unwrap()), skeleton, None);

    let before = ALLOCATIONS.get();
    for clip in &clips {
        pose.apply(Some(clip), 1.5, &layers);
    }
    assert_eq!(ALLOCATIONS.get(), before);
    drop(layers.clone());
    assert_ne!(ALLOCATIONS.get(), before);
}
