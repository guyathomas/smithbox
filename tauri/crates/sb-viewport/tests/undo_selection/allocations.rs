//! A box over 100,000 objects allocates nothing for each of them.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use sb_io::Vector3;
use sb_settings::ViewportSettings;
use sb_viewport::*;

use crate::user::{User, ALT};

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: everything is passed on to the allocator of the system
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|count| count.set(count.get() + 1));
        // SAFETY: the caller keeps the rules of `alloc`
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        // SAFETY: `place` is from `alloc` above
        unsafe { System.dealloc(place, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The allocations of this thread.
fn allocations<R>(run: impl FnOnce() -> R) -> (usize, R) {
    let before = COUNT.get();
    let result = run();
    (COUNT.get() - before, result)
}

#[test]
fn a_box_over_a_hundred_thousand_objects() {
    let rect = ViewportRect::new(0, 0, 1920, 1080);
    let settings = ViewportSettings::default();
    let mut camera = ViewportCamera::new(rect, &settings);
    camera.transform.position = Vector3::new(0.0, 0.0, -300.0);
    let view = camera.view(&settings);
    // A wall of boxes, wider than the view
    let objects = || {
        (0..100_000).map(|id| {
            let center = Vector3::new((id % 500) as f32 * 2.0 - 500.0, (id / 500) as f32 * 2.0 - 200.0, 0.0);
            (id, BoundingBox::around(center, Vector3::splat(0.5)), ObjectKind::MapPiece)
        })
    };
    let drag = || User::new("map", rect).drag(ALT, &[(10.0, 10.0), (1900.0, 1060.0)]).unwrap();
    let found = drag();
    let (count, number) = allocations(|| found.find(&view, &settings, objects()).count());
    assert_eq!(count, 0, "while it looks for them");
    assert!(number > 20_000, "{number}");

    let mut selection = Selection::default();
    let (count, change) = allocations(|| selection.select(found.mode, found.find(&view, &settings, objects())));
    assert_eq!(change.selected.len(), number);
    assert!(count < 60, "{count}: only the lists grow, to twice their size each time");
}
