//! Fit the ER catacomb's shadow-only material and part to a new, double-sided
//! hull. The FLVER vertices are already in target world space.
use super::{
    super::{config::HitFilter, game::Game, manifest::Manifest, objects::replace, stage::Stage},
    bounds::Bounds,
    place::{PartNames, Target},
};
use sb_assets::flver::flver2::{BoundingBoxes, Flver2};
use sb_containers::Bnd4;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::{SoulsFile, Vector3};
use sb_msb::er::MapFile;

const DONOR: &str = "m30_00_00_00";

fn number(output: &Game, target: &str, manifest: &mut Manifest) -> Result<String> {
    let prefix = format!("{target}|").to_ascii_lowercase();
    let key = format!("{prefix}mlightshell");
    if let Some(n) = manifest.models.get(&key) {
        if n.len() == 6 && n.bytes().all(|c| c.is_ascii_digit()) {
            return Ok(n.clone());
        }
        return Err(AppError::invalid("Invalid light shell model number."));
    }
    let folder = output.map_folder(target);
    let used: std::collections::BTreeSet<_> =
        manifest.models.iter().filter(|(key, _)| key.starts_with(&prefix)).map(|(_, n)| n).collect();
    let n = (900_000..1_000_000)
        .map(|n| n.to_string())
        .find(|n| {
            !used.contains(n)
                && !output.occupied_models.contains(&format!("m{n}"))
                && !output.exists(&format!("{folder}{target}_{n}.mapbnd.dcx"))
        })
        .ok_or_else(|| AppError::refused("No free light shell model number."))?;
    manifest.models.insert(key, n.clone());
    Ok(n)
}

pub fn fit(flver: &mut Flver2, bounds: Bounds, stem: &str, model: &str) -> Result<()> {
    let invalid = || AppError::invalid("The light shell donor is missing mesh data.");
    flver.meshes.truncate(1);
    let mesh = flver.meshes.first_mut().ok_or_else(invalid)?;
    let vertex = mesh.vertices.first().ok_or_else(invalid)?.clone();
    mesh.vertices.clear();
    mesh.face_sets.truncate(1);
    let face = mesh.face_sets.first_mut().ok_or_else(invalid)?;
    face.flags = 0;
    face.triangle_strip = false;
    face.cull_backfaces = false;
    face.indices.clear();
    let corners = bounds.corners();
    let faces = [[0, 2, 6, 4], [1, 5, 7, 3], [0, 4, 5, 1], [2, 3, 7, 6], [0, 1, 3, 2], [4, 6, 7, 5]];
    let inward =
        [Vector3::UNIT_X, -Vector3::UNIT_X, Vector3::UNIT_Y, -Vector3::UNIT_Y, Vector3::UNIT_Z, -Vector3::UNIT_Z];
    for (indices, normal) in faces.into_iter().zip(inward) {
        let first = mesh.vertices.len() as i32;
        for i in indices {
            let mut v = vertex.clone();
            v.position = corners[i];
            v.normal = normal;
            mesh.vertices.push(v);
        }
        face.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    let Bounds { min, max } = bounds;
    mesh.bounding_box = Some(BoundingBoxes { unk: (min + max) / 2., min: (max - min) / 2., max: Vector3::ZERO });
    flver.header.bounding_box_min = min;
    flver.header.bounding_box_max = max;
    for node in &mut flver.nodes {
        node.name = replace(&replace(&node.name, &format!("{DONOR}_000000"), stem), "m000000", model);
        node.bounding_box_min = min;
        node.bounding_box_max = max;
    }
    Ok(())
}

pub fn add(
    cx: &TaskContext,
    output: &Game,
    msb: &mut MapFile,
    target: &str,
    bounds: Bounds,
    manifest: &mut Manifest,
    stage: &mut Stage,
) -> Result<Option<String>> {
    let donor_path = format!("{}{DONOR}_000000.mapbnd.dcx", output.map_folder(DONOR));
    let (Some(binder), Some(map)) = (output.original(&donor_path)?, output.original(&output.msb_path(DONOR))?) else {
        stage.warnings.push(format!("Missing {DONOR} light shell donor or map. No shell added."));
        return Ok(None);
    };
    let vanilla = output.decode::<MapFile>(&map)?.0;
    let (Some(donor), Some(part)) = (
        vanilla.models.of_kind("MapPiece").find(|m| m.name == "m000000"),
        vanilla.parts.of_kind("MapPiece").find(|p| p.model_name.as_deref() == Some("m000000")),
    ) else {
        stage.warnings.push(format!("{DONOR} has no m000000 template. No shell added."));
        return Ok(None);
    };
    let number = number(output, target, manifest)?;
    let stem = format!("{target}_{number}");
    let model = format!("m{number}");
    if msb.models.entries.iter().any(|m| m.name.eq_ignore_ascii_case(&model)) {
        return Err(AppError::conflict(format!("The target map already contains the light shell model {model}.")));
    }
    let (mut bnd, compression) = output.decode::<Bnd4>(&binder)?;
    let mut file = bnd
        .files
        .into_iter()
        .find(|f| f.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().ends_with(".flver")))
        .ok_or_else(|| AppError::invalid("The light shell donor has no FLVER."))?;
    let mut flver = Flver2::from_bytes(&file.bytes)?;
    fit(&mut flver, bounds, &stem, &model)?;
    let name = file.name.as_deref().unwrap_or_default();
    file.name = Some(replace(&replace(name, &format!("{DONOR}_000000"), &stem), DONOR, target));
    file.bytes = flver.to_bytes()?;
    bnd.files = vec![file];
    let bytes = output.pack(cx, bnd.to_bytes()?, compression)?;
    let back = output.decode::<Bnd4>(&bytes)?.0;
    let file = back.files.first().ok_or_else(|| AppError::invalid("Empty light shell binder."))?;
    let back = Flver2::from_bytes(&file.bytes)?;
    if !matches!(back.meshes.as_slice(),[mesh] if mesh.vertices.len()==24 && matches!(mesh.face_sets.as_slice(),[f] if !f.cull_backfaces && f.indices.len()==36))
    {
        return Err(AppError::invalid("Light shell readback failed."));
    }
    stage.put(output, &format!("{}{stem}.mapbnd.dcx", output.map_folder(target)), bytes)?;
    let mut next = part.model(donor, &model);
    next.sib_path = replace(&next.sib_path, DONOR, target);
    msb.models.entries.push(next);
    let mut shell = part.clone();
    (shell.name, shell.instance_id) = PartNames::new(&msb.parts).next(&model)?;
    shell.model_name = Some(model.clone());
    shell.sib_path = replace(&shell.sib_path, DONOR, target);
    shell.position = Vector3::ZERO;
    shell.rotation = Vector3::ZERO;
    shell.scale = Vector3::ONE;
    shell.reset(8, &mut HitFilter::default())?;
    stage.notes.push(format!("Added light-blocking shell {} from {DONOR}.", shell.name));
    msb.parts.entries.push(shell);
    Ok(Some(model))
}
