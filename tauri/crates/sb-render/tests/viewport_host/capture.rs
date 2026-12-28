use super::*;
use sb_render::capture::CaptureRequest;
use sb_render::presenter::protocol::FrameRequest;

#[test]
fn captures_offscreen_and_while_connected_without_consuming_canvas_credits() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    host.shared.get::<Graphics>().set(&host.shared, card(&gpu));
    let options = ViewportOptions { editor: "map", game: ProjectType::ER, grids: None, lights: Default::default() };
    let mut observed = None;
    let (id, stage) = open(&host, options, |stage| {
        let (owner, log) = boxes(stage, Options::default());
        observed = Some(log);
        owner
    })
    .unwrap();
    let observed = observed.unwrap();
    let viewport = host.shared.get::<Viewports>().get(id).unwrap();
    let unchanged = stage.viewport.camera();
    for size in [[0, 1], [200, 9000], [8192, 8192]] {
        assert!(viewport.capture(CaptureRequest { size, ..Default::default() }).is_err());
    }
    let mut request = CaptureRequest { size: [163, 121], hide_helpers: false, material: true, ..Default::default() };
    let mut from_front = unchanged.clone();
    from_front.transform.position = Vector3::new(0.0, 0.0, -10.0);
    observed.lock().shot = Some(from_front.transform.position);
    let skipped: Vec<_> = (0..4).map(|_| viewport.capture(request.clone()).unwrap()).collect();
    assert!(viewport.capture(request.clone()).is_err());
    drop(skipped);
    let result = viewport.capture(request.clone()).unwrap().wait().unwrap();
    assert!(observed.lock().advances > 0, "detached owners must apply pending pose and lighting changes");
    assert_eq!(observed.lock().shot_size, [163, 121]);
    assert!(result.settled);
    let pixels = result.pixels;
    assert_eq!([pixels.width, pixels.height], request.size);
    assert_eq!(pixels.rgba.len(), 163 * 121 * 4);
    assert!(pixels.rgba.as_chunks::<4>().0.iter().any(|color| color != &pixels.rgba[..4]));
    assert_eq!(&pixels.png().unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    let images = result.material.unwrap();
    assert_eq!([images.width, images.height], request.size);
    for plane in [images.color, images.surface, images.indirect, images.glow] {
        assert_eq!(plane.len(), 163 * 121 * 4);
        assert!(plane.iter().all(|value| value.is_finite()));
    }
    assert_eq!(stage.viewport.camera(), unchanged);
    let pictures = Arc::new(Pictures(Mutex::default(), Default::default()));
    let connection = viewport.connect(pictures.clone());
    let mut camera = unchanged.clone();
    camera.transform.position.x += 500.0;
    request.camera = Some(camera);
    request.material = false;
    request.stable = false;
    let away = viewport.capture(request).unwrap().wait().unwrap();
    assert!(away.pixels.rgba != pixels.rgba);
    assert_eq!(stage.viewport.camera(), unchanged);
    assert_eq!(*pictures.0.lock(), 0);
    assert!(connection.request(FrameRequest { size: SIZE, pictures: 1, ..Default::default() }));
    let mut count = pictures.0.lock();
    let end = Instant::now() + Duration::from_secs(60);
    while *count == 0 {
        assert!(!pictures.1.wait_until(&mut count, end).timed_out());
    }
    assert_eq!(*count, 1);
    drop(count);
    assert_eq!(stage.viewport.camera().transform, unchanged.transform);
    connection.close();
    drop(viewport);
    join_close(close(&host, id));
    assert_eq!(Arc::strong_count(&observed), 1, "the scene is still in use");
}
