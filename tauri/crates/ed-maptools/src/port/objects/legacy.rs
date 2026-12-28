//! Static and breakable objects from DS1R, BB and DS3. Animation and cloth
//! belong to a different rigging system, and are explicitly listed as omissions.
use super::super::{
    collision,
    config::Surfaces,
    geometry,
    physics::{Physics, Templates},
    pieces::{vertex, Object, Pieces},
};
use super::{basename, path, replace, Names, Objects};
use sb_assets::{flver::flver2::Flver2, Tpf};
use sb_containers::{unwrap_dcx, BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_io::{SoulsFile, Vector3};

const TEMPLATE: &str = "/asset/aeg/aeg099/aeg099_200.geombnd.dcx";
fn name(file: &BinderFile) -> &str {
    file.name.as_deref().unwrap_or_default()
}
fn inner(file: &BinderFile, asset: &str) -> String {
    let folder = replace(name(file), r"\AEG099\", &format!("\\{}\\", &asset[..6]));
    replace(&folder, "AEG099_200", asset)
}
fn dummy(name: &str) -> bool {
    name.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("dummy"))
}

fn triangles(model: &Flver2) -> Result<Vec<Vector3>> {
    let mut vertices = Vec::new();
    for mesh in &model.meshes {
        let Some(set) = mesh.face_sets.iter().find(|s| s.flags == 0).or_else(|| mesh.face_sets.first()) else {
            continue;
        };
        let indices = set.triangulate(mesh.vertices.len() < u16::MAX as usize, false);
        for tri in indices.as_chunks::<3>().0 {
            for &index in tri {
                let v =
                    mesh.vertices.get(index as usize).ok_or_else(|| AppError::invalid("Invalid render triangle."))?;
                vertices.push(v.position);
            }
        }
    }
    Ok(vertices)
}

impl Objects<'_> {
    pub fn legacy(
        &mut self,
        cx: &TaskContext,
        pieces: &mut Pieces,
        surfaces: &Surfaces,
        models: &[&str],
        breakables: bool,
    ) -> Result<Names> {
        let mut names = Names::new();
        if models.is_empty() {
            return Ok(names);
        }
        let groups = self.target.groups(800, self.output);
        let hkx = Templates::read(self.output)?;
        let mut physics = Physics { templates: &hkx, surfaces, notes: vec![] };
        let donor = self
            .output
            .original(TEMPLATE)?
            .ok_or_else(|| AppError::not_found(format!("Missing template {TEMPLATE}.")))?;
        let (template, compression) = self.output.decode::<Bnd4>(&donor)?;
        let source = template
            .files
            .iter()
            .find(|f| name(f).to_ascii_lowercase().ends_with("aeg099_200.flver"))
            .ok_or_else(|| AppError::not_found("No FLVER template in AEG099_200."))?;

        for (i, original) in models.iter().enumerate() {
            self.stage.flush();
            cx.progress(i, models.len())?;
            let model = original.to_ascii_lowercase();
            if !model.strip_prefix('o').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
                self.stage.warnings.push(format!("Skipped invalid object name {model}."));
                continue;
            }
            let object_path = format!("/obj/{model}.objbnd.dcx");
            let Some(bytes) = self.input.optional(&object_path)? else {
                self.stage.warnings.push(format!("Missing {object_path}."));
                continue;
            };
            let binder = self.input.binder(&bytes)?;
            let find = |suffix: &str| {
                binder.iter().find(|f| basename(name(f)).eq_ignore_ascii_case(&format!("{model}{suffix}")))
            };
            if let Some(kind) = [".anibnd", ".clm2"]
                .iter()
                .find(|&&kind| binder.iter().any(|f| name(f).to_ascii_lowercase().ends_with(kind)))
            {
                self.stage.warnings.push(format!("Skipped {model} with unsupported {kind} data."));
                continue;
            }
            let Some(intact) = find(".flver") else {
                self.stage.warnings.push(format!("Missing intact FLVER in {object_path}."));
                continue;
            };
            let breakable = find("_1.flver");
            let broken = breakable.filter(|_| breakables);
            let asset = self.manifest.asset(&groups, "asset|", &model)?;
            let rename = |s: &str| replace(s, &model, &asset);
            for f in binder.iter().filter(|f| name(f).to_ascii_lowercase().ends_with(".tpf")) {
                pieces.textures.add(self.input.decode::<Tpf>(&f.bytes)?.0)?;
            }
            let mut geometry_files = Vec::new();
            let mut collision_files = Vec::new();
            let types = collision::compendium(self.input, &binder)?;
            for (src, suffix, index) in [(Some(intact), "", 0), (broken, "_1", 1)] {
                let Some(src) = src else { continue };
                let source_model = pieces.read_source(&src.bytes, true)?;
                let single = index == 0 && source_model.nodes.iter().filter(|n| !dummy(&n.name)).count() == 1;
                let bone = |s: &str| {
                    if single {
                        if dummy(s) {
                            s.to_owned()
                        } else {
                            asset.clone()
                        }
                    } else {
                        rename(s)
                    }
                };
                let mut converted = source_model.clone();
                let fixes = pieces.convert(
                    self.manifest,
                    &mut converted,
                    &format!("{model}{suffix}"),
                    &format!("{asset}{suffix}"),
                    Some(Object { broken: index != 0, rename: &bone }),
                )?;
                geometry::normalize(&mut converted);
                let data = converted.to_bytes()?;
                let back = Flver2::from_bytes(&data)?;
                vertex::check(&source_model, &back, &fixes)?;
                let file = inner(source, &asset).replace(&format!("{asset}.flver"), &format!("{asset}{suffix}.flver"));
                geometry_files.push(BinderFile::new(source.flags, 200 + index, Some(file), data));
                let Some(src) = find(&format!("{suffix}.hkx")) else { continue };
                let bones = back.nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>();
                let one = (index == 0).then(|| {
                    bones
                        .iter()
                        .copied()
                        .find(|s| s.eq_ignore_ascii_case(&asset))
                        .or_else(|| bones.iter().copied().find(|s| !dummy(s)))
                        .unwrap_or(&asset)
                });
                let render = if index == 0 { triangles(&source_model)? } else { vec![] };
                let built = collision::read(self.input, src, types.as_ref())
                    .and_then(|doc| physics.convert(&doc, &rename, one, &render));
                let built = match built {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        self.stage.warnings.push(format!("Skipped physics for {model}{suffix}: {e}"));
                        continue;
                    }
                };
                let doc = HavokDocument::read(&built, collision::profile(self.output.kind)?, None)?;
                let unbound = sb_hkgeom::collision::bodies(&doc.objects)?
                    .into_iter()
                    .filter_map(|b| b.name)
                    .filter(|s| !bones.iter().any(|n| n.eq_ignore_ascii_case(s)))
                    .collect::<Vec<_>>();
                if !unbound.is_empty() {
                    self.stage.warnings.push(format!(
                        "{asset}{suffix}: physics bodies without matching render bones: {}",
                        unbound.join(", ")
                    ));
                }
                let sample = hkx
                    .archive
                    .files
                    .iter()
                    .find(|f| f.id == 300 + index)
                    .ok_or_else(|| AppError::not_found("Missing object physics binder template."))?;
                let inner_compression = unwrap_dcx(&sample.bytes, &self.output.options)?.1;
                let data = if inner_compression == DcxType::None {
                    built
                } else {
                    self.output.pack(cx, built, inner_compression)?
                };
                let mut f = BinderFile::new(sample.flags, sample.id, Some(inner(sample, &asset)), data);
                f.compression_type = sample.compression_type;
                collision_files.push(f);
            }
            self.save(cx, &path(&asset, ".geombnd.dcx"), &template, geometry_files, compression)?;
            if !collision_files.is_empty() {
                self.save(cx, &path(&asset, "_l.geomhkxbnd.dcx"), &hkx.archive, collision_files, hkx.compression)?;
            }
            self.rows.object(&asset, &model, broken.is_some(), breakable.is_none() || broken.is_some())?;
            self.stage
                .notes
                .push(format!("{model} → {asset} ({})", if broken.is_some() { "breakable" } else { "static" }));
            names.insert(model, asset);
        }
        self.stage.notes.extend(physics.notes);
        Ok(names)
    }
}
