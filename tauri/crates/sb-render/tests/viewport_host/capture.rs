//! Pictures that are taken of a viewport, with a page and without

use std::sync::mpsc;

use sb_render::previews::Picture;

use super::*;

const LONG: Duration = Duration::from_secs(120);

/// The color at a place of the world, seen from 10 before the middle
fn color(picture: &Picture, x: f32) -> [u8; 3] {
    let camera = placed(picture.width, picture.height);
    let (at, _) = camera.view(&Default::default()).world_to_screen(X * x);
    let start = ((at.y as u32 * picture.width + at.x as u32) * 4) as usize;
    [0, 1, 2].map(|channel| picture.rgba[start + channel])
}

fn placed(width: u32, height: u32) -> sb_viewport::ViewportCamera {
    let rect = sb_viewport::ViewportRect::new(0, 0, width as i32, height as i32);
    let mut camera = sb_viewport::ViewportCamera::new(rect, &Default::default());
    camera.look_at(Vector3::new(0.0, 0.0, -10.0), Vector3::ZERO, &Default::default());
    camera
}

/// Looks at the middle
fn request() -> CaptureRequest {
    CaptureRequest {
        camera: Some(Box::new(|camera, settings| {
            camera.look_at(Vector3::new(0.0, 0.0, -10.0), Vector3::ZERO, settings);
        })),
        longest: LONG,
        ..Default::default()
    }
}

fn opened(host: &Arc<Host>, options: Options) -> (sb_render::presenter::ViewportId, Stage) {
    let what = ViewportOptions {
        editor: "map",
        game: ProjectType::ER,
        grids: Some(GridEditor::Map),
        lights: Default::default(),
    };
    open(host, what, move |stage| boxes(stage, options).0).unwrap()
}

fn take(stage: &Stage, request: CaptureRequest) -> mpsc::Receiver<Result<Capture, CaptureError>> {
    let (sender, receiver) = mpsc::channel();
    stage.viewport.capture(request, move |capture| sender.send(capture).unwrap());
    receiver
}

#[test]
fn pictures_are_taken_without_a_page() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    host.shared.update(|settings: &mut Settings| settings.map_editor.MapEditor_Grids.Primary.Display = true);
    host.shared.get::<Graphics>().set(&host.shared, card(&gpu));
    let (id, stage) = opened(&host, Options { has_target: true, ..Default::default() });
    // It looks elsewhere, and stays there
    let away = Vector3::new(500.0, 0.0, 0.0);
    stage.viewport.move_camera(move |order| order.camera.transform.position = away);

    let first = take(&stage, request());
    let images = take(&stage, CaptureRequest { size: [96, 64], images: true, ..request() });
    let capture = first.recv_timeout(LONG).unwrap().unwrap();
    assert!(capture.is_settled && capture.images.is_none());
    let picture = &capture.picture;
    assert_eq!([picture.width, picture.height], [768, 512]);
    assert!(picture.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    assert!([-3.0, 0.0, 3.0].iter().all(|x| color(picture, *x) != [0; 3]));
    assert_eq!([-1.5, 1.5].map(|x| color(picture, x)), [[0; 3]; 2]);

    // The numbers from before the effects are of the same view
    let capture = images.recv_timeout(LONG).unwrap().unwrap();
    let images = capture.images.unwrap();
    assert_eq!([images.width, images.height, capture.picture.width, capture.picture.height], [96, 64, 96, 64]);
    for numbers in [&images.color, &images.surface, &images.indirect, &images.glow] {
        assert_eq!(numbers.len(), 96 * 64 * 4);
    }
    let middle = (32 * 96 + 48) * 4;
    assert!(images.color[middle..middle + 3].iter().any(|v| *v > 0.0));

    // The same again gives the same
    let again = take(&stage, request()).recv_timeout(LONG).unwrap().unwrap();
    assert!(again.picture == *picture);

    // It was never moved
    assert_eq!(stage.viewport.camera().transform.position, away);

    // Helpers are only there if they are wanted. From above the grid is on the black between the boxes.
    let above = |hides_helpers| CaptureRequest {
        hides_helpers,
        camera: Some(Box::new(|camera, settings| {
            camera.look_at(Vector3::new(0.0, 8.0, -10.0), Vector3::ZERO, settings);
        })),
        ..request()
    };
    let [with, without] = [false, true].map(|hides| take(&stage, above(hides)));
    let lit = |picture: &Picture| picture.rgba.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] != [0; 3]).count();
    let [with, without] = [with, without].map(|taken| lit(&taken.recv_timeout(LONG).unwrap().unwrap().picture));
    assert!(with > without + 1000, "{with} {without}");

    close(&host, id);
}

#[test]
fn a_viewport_that_is_closed_answers() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    host.shared.get::<Graphics>().set(&host.shared, card(&gpu));
    let (id, stage) = opened(&host, Options::default());
    let answers: Vec<_> = (0..4).map(|_| take(&stage, request())).collect();
    close(&host, id);
    for answer in answers {
        let answer = answer.recv_timeout(LONG).unwrap();
        assert!(matches!(answer, Ok(_) | Err(CaptureError::Closed)));
    }
    let end = Instant::now() + LONG;
    while stage.viewport.is_open() {
        assert!(Instant::now() < end, "it stays open");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(take(&stage, request()).recv_timeout(LONG).unwrap(), Err(CaptureError::Closed));
}

#[test]
fn it_waits_for_the_exposure_or_gives_up() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Render_Mode = 1;
        settings.viewport.Viewport_Post_Taa = true;
    });
    host.shared.get::<Graphics>().set(&host.shared, card(&gpu));
    let (id, stage) = opened(&host, Options { adapts: true, ..Default::default() });
    let late = CaptureRequest { longest: Duration::ZERO, ..request() };
    assert!(!take(&stage, late).recv_timeout(LONG).unwrap().unwrap().is_settled);
    let smooth = CaptureRequest { is_stable: false, ..request() };
    assert!(take(&stage, smooth).recv_timeout(LONG).unwrap().unwrap().is_settled);
    close(&host, id);
}
