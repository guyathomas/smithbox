//! The commands of `viewport_ui`, called as the page does

use sb_contract::event::ViewportChange;
use sb_contract::{assert_bindings, Answer, Call, Event, EventSink};
use sb_render::viewport_ui;
use sb_settings::ViewportSettings;
use serde_json::{json, Value};

use super::*;

#[test]
fn bindings() {
    assert_bindings("sb-render/viewport_ui", viewport_ui::register);
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

/// An open viewport that draws whenever something changes
struct Opened {
    host: Arc<Host>,
    stage: Stage,
    events: Arc<Events>,
    id: u32,
    _connection: Box<dyn std::any::Any>,
}

impl Opened {
    fn new(gpu: &TestGpu, what: ViewportOptions, options: Options) -> Self {
        let host = host();
        host.shared.get::<Graphics>().set(&host.shared, card(gpu));
        let events = Arc::<Events>::default();
        host.subscribe(events.clone());
        let (id, stage) = open(&host, what, |stage| boxes(stage, options).0).unwrap();
        let viewport = host.shared.get::<Viewports>().get(id).unwrap();
        let connection = viewport.connect(Arc::new(Pictures(Mutex::default(), Default::default())));
        let request =
            sb_render::presenter::protocol::FrameRequest { size: SIZE, pictures: 100_000, ..Default::default() };
        assert!(connection.request(request));
        Self { host, stage, events, id: id.0, _connection: Box::new(connection) }
    }

    fn call(&self, name: &str, args: Value) -> sb_contract::Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: None, args })?;
        let Answer::Json(text) = answer else { panic!("{name} answers with bytes") };
        Ok(serde_json::from_str(&text).unwrap())
    }

    fn ask(&self, name: &str) -> Value {
        self.call(name, json!(self.id)).unwrap()
    }

    fn set_camera(&self, change: Value) {
        self.call("viewport/set-camera", json!({ "viewport": self.id, "change": change })).unwrap();
    }

    fn set_grid(&self, grid: &str, change: Value) {
        self.call("viewport/set-grid", json!({ "viewport": self.id, "grid": grid, "change": change })).unwrap();
    }

    /// The viewport follows on its own thread
    fn until(&self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !is_so(self) {
            assert!(Instant::now() < end, "{what} never happens");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn told(&self, change: ViewportChange) -> bool {
        let events = self.events.0.lock();
        events
            .iter()
            .any(|event| matches!(event, Event::ViewportChanged(it) if it.viewport == self.id && it.change == change))
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        join_close(close(&self.host, sb_render::presenter::ViewportId(self.id)));
    }
}

const MAP: ViewportOptions = ViewportOptions {
    editor: "map",
    game: ProjectType::ER,
    grids: Some(GridEditor::Map),
    lights: LightOptions { volumes: true, map: false },
};

fn about(value: &Value, number: f64) -> bool {
    (value.as_f64().unwrap() - number).abs() < 1e-3
}

#[test]
fn the_camera_is_changed_within_its_limits_and_kept_for_the_next() {
    let Some(gpu) = gpu() else { return };
    let viewport = Opened::new(&gpu, MAP, Options::default());
    let info = viewport.ask("viewport/info");
    assert_eq!(info["editor"], "map");
    assert_eq!(
        [&info["hasGrids"], &info["lightVolumes"], &info["mapLighting"]],
        [&json!(true), &json!(true), &json!(false)]
    );

    viewport.set_camera(json!({ "kind": "mode", "mode": "Orthographic" }));
    viewport.until("the mode", |it| it.ask("viewport/camera")["mode"] == "Orthographic");
    viewport.until("the event", |it| it.told(ViewportChange::Camera));

    for (value, to, becomes) in [
        ("speedNormal", 1e9, 9999.0),
        ("panSensitivity", 0.0, 1.0),
        ("orthographicSize", 50.0, 50.0),
        ("obliqueAngle", 100.0, 90.0),
        ("sliceThickness", 8.0, 8.0),
        ("sliceDistance", -12.5, -12.5),
    ] {
        viewport.set_camera(json!({ "kind": "value", "value": value, "to": to }));
        viewport.until(value, |it| about(&it.ask("viewport/camera")[value], becomes));
    }
    viewport.set_camera(json!({ "kind": "slice", "on": true }));
    viewport.until("the slice", |it| it.ask("viewport/camera")["slice"] == true);
    let settings = viewport.host.shared.get::<Settings>().viewport.clone();
    assert_eq!(settings.Viewport_Camera_MoveSpeed_Normal, 9999.0);
    assert_eq!((settings.Viewport_DefaultOrthographicSize, settings.Viewport_Slice_Half_Depth), (50.0, 4.0));

    viewport.set_camera(json!({ "kind": "oblique", "preset": "Cabinet" }));
    viewport.until("the preset", |it| it.ask("viewport/camera")["mode"] == "Oblique");
    assert!(about(&viewport.ask("viewport/camera")["obliqueScaling"], 0.5));

    viewport.host.shared.update(|settings: &mut Settings| settings.viewport.Viewport_Camera_FOV = 100.0);
    viewport.set_camera(json!({ "kind": "reset" }));
    let defaults = Settings::default().viewport;
    let speed = f64::from(defaults.Viewport_Camera_MoveSpeed_Normal);
    viewport.until("the reset", |it| about(&it.ask("viewport/camera")["speedNormal"], speed));
    let settings = viewport.host.shared.get::<Settings>().viewport.clone();
    assert_eq!(settings.Viewport_Camera_FOV, defaults.Viewport_Camera_FOV);
    assert_eq!(settings.Viewport_Slice_Half_Depth, defaults.Viewport_Slice_Half_Depth);
    // It changes no mode
    assert_eq!(viewport.ask("viewport/camera")["mode"], "Oblique");
}

#[test]
fn grids_are_changed_and_follow_the_selection() {
    let Some(gpu) = gpu() else { return };
    let place = Transform::new(X * 7.0, Quaternion::from_axis_angle(Vector3::UNIT_Y, 0.5), Vector3::ONE);
    let options = Options { selection: Some(place), ..Default::default() };
    let viewport = Opened::new(&gpu, MAP, options);
    let grid = |it: &Opened, index: usize| it.ask("viewport/grids")["grids"][index].clone();

    viewport.set_grid("Secondary", json!({ "kind": "toggleMoving" }));
    let state = viewport.ask("viewport/grids");
    assert_eq!((&state["current"], &state["moving"]), (&json!("Secondary"), &json!(true)));
    assert_eq!(state["grids"][1]["visible"], true);
    assert!(viewport.told(ViewportChange::Grids));
    viewport.set_grid("Primary", json!({ "kind": "select" }));
    let state = viewport.ask("viewport/grids");
    assert_eq!((&state["current"], &state["moving"]), (&json!("Primary"), &json!(false)));

    viewport.set_grid("Primary", json!({ "kind": "squareSize", "size": -1.0 }));
    viewport.set_grid("Primary", json!({ "kind": "squares", "count": 0 }));
    viewport.set_grid("Primary", json!({ "kind": "color", "color": [0.0, 0.5, 1.0] }));
    viewport.set_grid("Primary", json!({ "kind": "followsCamera", "on": true }));
    let primary = grid(&viewport, 0);
    assert!(about(&primary["squareSize"], 0.001) && about(&primary["width"], 0.002));
    assert_eq!((&primary["squares"], &primary["color"]), (&json!(1), &json!([0.0, 0.5, 1.0])));
    assert_eq!(primary["followsCamera"], true);

    let before = grid(&viewport, 2)["rotation"].clone();
    viewport.set_grid("Tertiary", json!({ "kind": "moveToSelection" }));
    viewport.until("the grid moves", |it| about(&grid(it, 2)["position"][0], 7.0));
    assert_eq!(grid(&viewport, 2)["rotation"], before);
    viewport.set_grid("Tertiary", json!({ "kind": "alignToSelection" }));
    viewport.until("the grid turns", |it| grid(it, 2)["rotation"] != before);
    viewport.set_grid("Tertiary", json!({ "kind": "resetPosition" }));
    viewport.set_grid("Tertiary", json!({ "kind": "resetRotation" }));
    let tertiary = grid(&viewport, 2);
    assert_eq!([&tertiary["position"], &tertiary["rotation"]], [&json!([0.0, 0.0, 0.0]); 2]);

    let without = Opened::new(&gpu, ViewportOptions { editor: "timeact", grids: None, ..MAP }, Options::default());
    assert!(without.call("viewport/grids", json!(without.id)).is_err());
    assert!(without.call("viewport/info", json!(9999)).is_err());
}

#[test]
fn the_numbers_of_a_picture_are_there_and_no_resources_without_a_loader() {
    let Some(gpu) = gpu() else { return };
    let viewport = Opened::new(&gpu, MAP, Options::default());
    let place = Vector3::new(0.0, 0.0, -10.0);
    viewport.stage.viewport.move_camera(move |order| order.camera.transform.position = place);
    viewport.until("a picture with the boxes", |it| it.ask("viewport/frame-times")["visible"].as_u64() >= Some(3));
    let numbers = viewport.ask("viewport/frame-times");
    let [cull, build, total] = ["cull", "build", "total"].map(|name| numbers[name].as_f64().unwrap());
    assert!(cull > 0.0 && build > 0.0 && total >= cull + build, "{numbers}");
    assert!(viewport.stage.viewport.resources().is_none());
    assert_eq!(viewport.ask("viewport/loads")["categories"], json!([]));
    let list = json!({ "viewport": viewport.id, "tab": "Resources", "filter": "", "exact": false });
    assert_eq!(viewport.call("viewport/resources", list).unwrap(), json!([]));
}

#[test]
fn it_says_how_the_picture_is_lit() {
    let Some(gpu) = gpu() else { return };
    let viewport = Opened::new(&gpu, MAP, Options { adapts: true, ..Default::default() });
    let set = |change: fn(&mut ViewportSettings)| {
        viewport.host.shared.update(|settings: &mut Settings| change(&mut settings.viewport));
        viewport.stage.viewport.changed();
    };
    let place = Vector3::new(0.0, 0.0, -10.0);
    viewport.stage.viewport.move_camera(move |order| order.camera.transform.position = place);
    viewport.until("a picture with the boxes", |it| it.ask("viewport/frame-times")["visible"].as_u64() >= Some(3));
    // In Editor mode none of it is there
    let plain = viewport.ask("viewport/look");
    assert_eq!((&plain["effects"], &plain["exposure"], &plain["shadowEnds"]), (&json!([]), &Value::Null, &json!([])));
    assert_eq!((&plain["isLitByMap"], &plain["volumes"], &plain["rain"]), (&json!(false), &json!(0), &Value::Null));

    set(|settings| {
        settings.Viewport_Render_Mode = 1;
        settings.Viewport_Map_Lighting = true;
        settings.Viewport_Post_Effects = true;
        settings.Viewport_Post_Auto_Exposure = true;
        settings.Viewport_Post_Bloom = true;
        settings.Viewport_Shadows = true;
    });
    viewport.until("the exposure is measured", |it| {
        let look = it.ask("viewport/look");
        look["isLitByMap"] == json!(true) && look["exposure"].is_object()
    });
    let lit = viewport.ask("viewport/look");
    assert!(lit["effects"].as_array().unwrap().contains(&json!("Bloom")), "{lit}");
    assert!(lit["whitePoint"].as_f64() > Some(0.0) && !lit["toneMap"].as_str().unwrap().is_empty(), "{lit}");
    // Debug primitives do not cast shadows. The depth pass test covers a real caster.
    assert_eq!(lit["shadowEnds"], json!([]));
    set(|settings| settings.Viewport_Render_Mode = 0);
    viewport.until("post effects and exposure are off", |it| {
        let look = it.ask("viewport/look");
        look["effects"] == json!([]) && look["exposure"] == Value::Null && look["isLitByMap"] == json!(false)
    });
}
