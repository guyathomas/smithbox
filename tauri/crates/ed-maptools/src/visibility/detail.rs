//! Low-detail detection uses object scale in the world, not the file's
//! original model-space density.
use super::*;
use sb_settings::Settings;

#[derive(Serialize, TS)]
pub(super) struct Scan {
    instance: u32,
    unloaded: usize,
    candidates: Vec<Candidate>,
}

#[derive(Serialize, TS)]
struct Candidate {
    id: u32,
    name: String,
    model: String,
    map: String,
    named: bool,
    sparse: bool,
    density: f32,
    size: f32,
}

fn metrics(triangles: u32, surface: f32, diameter: f32, determinant: f32) -> (f32, f32) {
    let scale = determinant.abs().cbrt();
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1. };
    let area = surface * scale * scale;
    let density = if area > 0.0 { triangles as f32 / area } else { f32::MAX };
    (density, diameter * scale)
}

pub(super) fn scan(p: &Project, view: u32) -> Result<Scan> {
    let settings = p.shared.get::<Settings>();
    let cfg = &settings.map_editor;
    if !cfg.Toolbar_LowDetail_Use_Naming && !cfg.Toolbar_LowDetail_Use_Density {
        return Err(AppError::invalid("Enable naming or density checks"));
    }
    let instance = p.parts.get::<MapViews>()?.get(view)?.instance();
    let maps = p.parts.get::<MapSession>()?;
    let mut unloaded = 0;
    let mut candidates = Vec::new();
    for part in scene::object_models(p, view, &[])? {
        let map = maps.map(part.map)?;
        if map.entity(part.object)?.kind() != EntityKind::Part {
            continue;
        }
        let Some(data) = part.model else {
            unloaded += usize::from(part.model_requested);
            continue;
        };
        if data.triangle_count == 0 {
            continue;
        }
        let (density, size) =
            metrics(data.triangle_count, data.surface_area, data.bounds.size().length(), part.world.determinant());
        let named = cfg.Toolbar_LowDetail_Use_Naming && data.has_low_detail_name;
        let sparse = cfg.Toolbar_LowDetail_Use_Density
            && density < cfg.Toolbar_LowDetail_Max_Density
            && size >= cfg.Toolbar_LowDetail_Min_Size;
        if !(named || sparse) || !density.is_finite() || !size.is_finite() {
            continue;
        }
        let model = match map.value(part.object, "ModelName") {
            Ok(Value::String(name)) => name,
            _ => String::new(),
        };
        candidates.push(Candidate {
            id: part.object,
            name: part.name,
            map: map.name().to_owned(),
            model,
            named,
            sparse,
            density,
            size,
        });
    }
    candidates.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Scan { instance, unloaded, candidates })
}

#[derive(Deserialize, TS)]
pub(super) struct Apply {
    view: u32,
    instance: u32,
    objects: Vec<u32>,
    visible: Option<bool>,
}

pub(super) fn apply(p: &mut Project, args: Apply) -> Result<()> {
    let scan = scan(p, args.view)?;
    let ids: HashSet<_> = scan.candidates.iter().map(|c| c.id).collect();
    if args.instance != scan.instance || args.objects.iter().any(|id| !ids.contains(id)) {
        return Err(AppError::conflict("The low detail candidates changed. Scan again."));
    }
    if let Some(visible) = args.visible {
        page::set_objects_visible(p, args.view, &args.objects, Some(visible))
    } else {
        select(p, args.view, &args.objects, SelectMode::Replace)
    }
}

#[test]
fn mirrored_and_non_uniform_scales_preserve_the_volume_based_check() {
    assert_eq!(metrics(16, 8., 40., -8.), (0.5, 80.));
    assert_eq!(metrics(16, 8., 40., 0.), (2., 40.));
    assert_eq!(metrics(4, 0., 50., 1.), (f32::MAX, 50.));
}
