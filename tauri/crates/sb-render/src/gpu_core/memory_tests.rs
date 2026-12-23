//! What the pools do when the card has no memory left. No driver can be made to run out of it, so `Gpu` pretends.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::{Mutex, MutexGuard};
use wgpu::BufferUsages;

use super::*;

/// A card, and what keeps other tests from using one meanwhile: the Vulkan validation layers sometimes crash when a card is
/// opened while another is used. Give the first a name, so that it is kept until the test ends.
pub(super) fn gpu() -> Option<(MutexGuard<'static, ()>, Arc<Gpu>)> {
    static ALONE: Mutex<()> = Mutex::new(());
    let alone = ALONE.lock();
    match Gpu::open(GpuOptions { validation: true, ..Default::default() }) {
        Ok(gpu) => Some((alone, gpu)),
        Err(error) if std::env::var("SMITHBOX_REQUIRE_GPU").is_ok_and(|value| !value.is_empty()) => panic!("{error}"),
        Err(_) => None,
    }
}

fn update(gpu: &Gpu, pool: &BufferPool) -> bool {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let replaced = pool.update(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    replaced
}

fn read(gpu: &Gpu, pool: &BufferPool, slot: &BufferSlot) -> Vec<u8> {
    read_buffer(gpu, &pool.buffer(), slot.offset()..slot.offset() + slot.size()).unwrap()
}

#[test]
fn a_pool_that_can_not_grow_says_so_and_can_grow_later() {
    let Some((_alone, gpu)) = gpu() else { return };
    let pool = BufferPool::new(&gpu, "test", 1 << 20, BufferUsages::STORAGE).unwrap();
    let first = pool.allocate(1 << 19, 4).unwrap();
    first.write(&[1; 1 << 19]);

    gpu.largest_buffer.store(2 << 20, SeqCst);
    let before = pool.stats();
    assert!(pool.allocate(2 << 20, 4).is_err());
    assert_eq!(pool.stats(), before);
    assert!(!update(&gpu, &pool));

    // There is memory for what is needed, but not for growing by more
    let second = pool.allocate(1 << 20, 4).unwrap();
    second.write(&[2; 1 << 20]);
    assert_eq!(pool.stats().size, 3 << 19);
    gpu.largest_buffer.store(u64::MAX, SeqCst);
    // It grows twice before the update
    let third = pool.allocate(2 << 20, 4).unwrap();
    third.write(&[3; 2 << 20]);
    assert!(update(&gpu, &pool));
    assert_eq!(pool.buffer().size(), pool.stats().size);
    for (slot, value) in [(&first, 1), (&second, 2), (&third, 3)] {
        assert!(read(&gpu, &pool, slot).iter().all(|&byte| byte == value));
    }
    assert_eq!(gpu.errors(), Vec::<String>::new());
}

#[test]
fn a_pool_does_not_grow_for_what_never_fits() {
    let Some((_alone, gpu)) = gpu() else { return };
    let pool = BufferPool::new(&gpu, "test", 1024, BufferUsages::STORAGE).unwrap();
    let _first = pool.allocate(96, 96).unwrap();
    let limit = gpu.device.limits().max_storage_buffer_binding_size;
    assert!(pool.allocate(limit / 96 * 96, 96).is_err());
    assert_eq!(pool.stats().size, 1024);
}

#[test]
fn writes_wait_for_memory() {
    let Some((_alone, gpu)) = gpu() else { return };
    let pool = BufferPool::new(&gpu, "test", 1024, BufferUsages::STORAGE).unwrap();
    let slot = pool.allocate(8, 4).unwrap();
    slot.write(&[1; 8]);
    gpu.largest_buffer.store(0, SeqCst);
    update(&gpu, &pool);
    slot.write_at(4, &[2; 4]);
    assert_eq!(pool.waiting(), 12);
    gpu.largest_buffer.store(u64::MAX, SeqCst);
    update(&gpu, &pool);
    assert_eq!(pool.waiting(), 0);
    assert_eq!(read(&gpu, &pool, &slot), [1, 1, 1, 1, 2, 2, 2, 2]);
    assert_eq!(gpu.errors(), ["no memory to fill test (8 bytes)"]);
}

#[test]
fn a_mesh_without_memory_fails_and_the_next_ones_do_not() {
    let Some((_alone, gpu)) = gpu() else { return };
    let pool = GeometryPool::new(&gpu);
    let called = Arc::new(AtomicUsize::new(0));
    let add = || {
        let slot = pool.add(vec![1; 60], 20, vec![0; 6]).unwrap();
        let called = called.clone();
        assert!(!slot.failed() && slot.when_uploaded(move || _ = called.fetch_add(1, SeqCst)));
        slot
    };
    let first = add();
    gpu.largest_buffer.store(0, SeqCst);
    pool.flush();
    assert!(first.failed() && first.buffers().is_none() && !first.update_vertices(&[2; 60]));
    assert_eq!((called.load(SeqCst), pool.footprint()), (1, (0, 0)));

    gpu.largest_buffer.store(u64::MAX, SeqCst);
    let second = add();
    pool.flush();
    assert!(!second.failed() && second.buffers().is_some());
    assert_eq!((called.load(SeqCst), pool.footprint()), (2, (60, 8)));
    drop((first, second));
    assert_eq!(pool.footprint(), (0, 0));
    assert_eq!(gpu.errors(), ["no video memory for 1 meshes (68 bytes)"]);
}
