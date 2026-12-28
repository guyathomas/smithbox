use super::{
    collision::{Layers, Summary},
    config::Surfaces,
    ernr::materials::{Catalog, Materials},
    map_binders::{Builder, Converter},
    msb::{
        place::Placement,
        source::{models, Source},
        Destination,
    },
    objects::{Names, Objects},
    pair::{PortRequest, Route, Selected},
    params::{Rows, Target},
    pieces::Pieces,
    stage::{self, PortReport, Stage},
};
use sb_contract::{AppError, Result, TaskContext};

pub(super) fn port(cx: TaskContext, mut request: PortRequest) -> Result<PortReport> {
    let selected = Selected::new(&cx, &request.source)?;
    let pair = selected.pair;
    request.options(pair)?;
    let mut stage = Stage::default();
    stage.start(&cx)?;
    let result =
        convert(&cx, &request, &selected, &mut stage).map_err(|error| stage.failed(&cx, &selected, &request, error));
    drop(stage);
    super::report::finished(&cx);
    result
}

fn convert(cx: &TaskContext, request: &PortRequest, selected: &Selected, stage: &mut Stage) -> Result<PortReport> {
    let pair = selected.pair;
    let source_map = &request.source_map;
    let target = &request.target_map;
    cx.title(format!("{} {source_map} → {} {target}", pair.source, pair.target));
    for (role, descriptor) in [("Input", selected.source.as_ref()), ("Output", &selected.target.descriptor)] {
        stage.notes.push(format!(
            "{role} {}: {} over {}",
            descriptor.project_name, descriptor.project_path, descriptor.data_path
        ));
    }
    stage.notes.push(format!(
        "{source_map} -> {target}, offset {:?}, clear {}, collision {}, assets {}, breakables {}, light shell {}",
        request.offset,
        request.clear_target,
        request.collision,
        request.objects,
        request.breakables,
        request.light_shell
    ));
    stage.step(cx, "Reading project files");
    cx.read(|p| stage::closed(p, target))?;
    let (input, mut output) = selected.games(&cx.part(0., 0.04))?;
    let destination = Destination::read(&mut output, target)?;
    let mut manifest = stage::manifest(&output, pair)?;
    stage.claim(&manifest);
    let source = Source::read(cx, &input, source_map, stage)?;
    let folder = if pair.route == Route::Ds3 { input.model_map_id(source_map) } else { None };
    let folder = folder.as_deref().unwrap_or(source_map);
    if folder != source_map {
        stage.notes.push(format!("Using {folder} for {source_map} model files."));
    }
    let surfaces: Surfaces = pair.config("HitMaterials.json")?;
    let objects = source.asset_models();
    let asset_table = (request.objects && !objects.is_empty()).then(|| cx.read(Target::capture)).transpose()?;
    let mut rows = Rows::default();
    let mut assets = Names::new();

    cx.progress(4, 100)?;
    stage.step(cx, "Converting map pieces and materials");
    let mut builder = Builder { request, folder, input: &input, output: &output, manifest: &mut manifest, stage };
    let built = if matches!(pair.route, Route::Ds3 | Route::Sdt) {
        let mut pieces = Pieces::new(pair.config("Materials.json")?, target, builder.manifest, &output.paths)?;
        pieces.open(&cx.part(0.04, 0.12), &input, &output, source_map)?;
        let built = builder.pieces(&cx.part(0.12, 0.41), &source, Converter::Legacy(&mut pieces))?;
        if let Some(table) = &asset_table {
            stage.step(cx, "Converting objects and physics");
            let mut writer = Objects {
                input: &input,
                output: &output,
                stage,
                manifest: &mut manifest,
                rows: &mut rows,
                target: table,
            };
            assets = writer.legacy(&cx.part(0.41, 0.55), &mut pieces, &surfaces, &objects, request.breakables)?;
        }
        stage.step(cx, "Writing materials and textures");
        stage.matbins(cx, &output, &pieces.product, false, &mut manifest)?;
        stage.legacy_textures(&cx.part(0.55, 0.78), &input, &output, source_map, &mut pieces, &mut manifest)?;
        built
    } else {
        let mut materials = Materials::new(
            pair,
            Catalog::read(cx, &input)?,
            Catalog::read(cx, &output)?,
            &output.paths,
            builder.manifest,
        )?;
        let built = builder.pieces(&cx.part(0.12, 0.41), &source, Converter::Modern(&mut materials))?;
        if let Some(table) = &asset_table {
            stage.step(cx, "Converting assets and physics");
            let mut writer = Objects {
                input: &input,
                output: &output,
                stage,
                manifest: &mut manifest,
                rows: &mut rows,
                target: table,
            };
            assets = writer.modern(&cx.part(0.41, 0.55), &mut materials, &objects)?;
        }
        stage.step(cx, "Writing materials and textures");
        stage.matbins(cx, &output, &materials.product, true, &mut manifest)?;
        stage.modern_textures(&cx.part(0.55, 0.78), &input, &output, &mut materials)?;
        built
    };

    cx.progress(78, 100)?;
    let mut collision = if request.collision {
        stage.step(cx, "Building collision layers");
        let layers =
            Layers { input: &input, output: &output, source: folder, source_map, target, surfaces: &surfaces, pair };
        layers.build(&cx.part(0.78, 0.93), &mut manifest, &models(&source.collisions), |path, h, d, files| {
            stage.split(&output, path, h, d, files)
        })?
    } else {
        Summary::default()
    };
    stage.notes.append(&mut collision.notes);
    stage.warnings.append(&mut collision.warnings);
    if request.clear_target && built.numbers.is_empty() && assets.is_empty() && collision.numbers.is_empty() {
        return Err(AppError::refused("Nothing could be ported. The target map was left intact."));
    }
    cx.progress(93, 100)?;
    stage.step(cx, "Checking map placements and asset rows");
    let placement =
        Placement { source: &source, request, pair, pieces: &built, collision: &collision, assets: &assets };
    placement.write(cx, &output, &mut manifest, stage, destination)?;
    let plan = rows.prepare(cx, &input, asset_table, &mut manifest, &mut stage.notes)?;
    cx.progress(98, 100)?;
    stage.step(cx, "Saving the port to the target project");
    stage.publish(cx, request, pair, &output, manifest, plan)
}
