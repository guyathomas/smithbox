//! AEG models keep their binder structure across ER, Nightreign and DB_NT.
//! DB_NT's Havok entries use the same SDK with a different class layout.
use super::super::{
    collision,
    ernr::{materials::Materials, root},
    geometry,
    manifest::asset_id,
};
use super::{path, replace, Names, Objects};
use sb_assets::flver::flver2::Flver2;
use sb_containers::{unwrap_dcx, BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_havok::{HavokCompendium, HavokDocument, HavokSource, ObjectGraph};
use sb_hkgeom::builders::hkp;
use sb_io::SoulsFile;
use std::sync::Arc;

fn rename(name: &str, source: ProjectType, target: ProjectType, model: &str, asset: &str, folder: &str) -> String {
    let name = replace(name, model, asset);
    let name = replace(&name, &format!("\\{}\\", &model[..6]), &format!("\\{}\\", &asset[..6]));
    if source == ProjectType::DB_NT && !name.contains(r":\") {
        format!(r"{}\asset\aeg\{}\{asset}\{folder}{name}", root(target), &asset[..6])
    } else {
        replace(&name, root(source), root(target))
    }
}

fn rename_inside(data: &mut [u8], model: &str, asset: &str) -> Result<bool> {
    if asset_id(model).is_none() || asset_id(asset).is_none() {
        return Err(AppError::invalid("Expected two AEG model names."));
    }
    let mut changed = false;
    let encode = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    for (from, to) in [
        (model.to_ascii_uppercase(), asset.to_ascii_uppercase()),
        (model.to_ascii_lowercase(), asset.to_ascii_lowercase()),
    ] {
        if from == to {
            continue;
        }
        let (a, b) = (encode(&from), encode(&to));
        for (a, b) in [(a.as_slice(), b.as_slice()), (from.as_bytes(), to.as_bytes())] {
            let mut pos = 0;
            while let Some(i) = data[pos..].windows(a.len()).position(|w| w == a) {
                pos += i;
                data[pos..pos + a.len()].copy_from_slice(b);
                pos += a.len();
                changed = true;
            }
        }
    }
    Ok(changed)
}

fn retarget(
    raw: &[u8],
    source: ProjectType,
    target: ProjectType,
    types: Option<&Arc<HavokCompendium>>,
) -> Result<Vec<u8>> {
    let mut doc = HavokDocument::read(raw, collision::profile(source)?, types)?;
    let expected = doc.objects.len();
    let profile = collision::profile(target)?;
    let mut objects = ObjectGraph::new(profile.registry());
    doc.root = hkp::copy_object(&doc.objects, doc.root, &mut objects)?;
    doc.objects = objects;
    doc.profile = profile;
    doc.source = HavokSource::Tagfile(None);
    doc.compendium = None;
    let encoded = doc.write()?;
    if HavokDocument::read(&encoded, profile, None)?.objects.len() != expected {
        return Err(AppError::invalid("Havok object count differs after retargeting."));
    }
    Ok(encoded)
}

impl Objects<'_> {
    fn embedded(
        &mut self,
        cx: &TaskContext,
        file: &mut BinderFile,
        model: &str,
        asset: &str,
        convert: bool,
        types: Option<&Arc<HavokCompendium>>,
    ) -> Result<bool> {
        let (raw, compression) = unwrap_dcx(&file.bytes, &self.input.options)?;
        let mut raw = raw.into_owned();
        let mut success = false;
        if convert {
            match retarget(&raw, self.input.kind, self.output.kind, types) {
                Ok(data) => {
                    raw = data;
                    success = true;
                }
                Err(error) => self.stage.warnings.push(format!(
                    "{model} {}: retained source Havok layout ({error}).",
                    file.name.as_deref().unwrap_or_default()
                )),
            }
        }
        if rename_inside(&mut raw, model, asset)? || success {
            file.bytes = if compression == DcxType::None { raw } else { self.output.pack(cx, raw, compression)? };
        }
        Ok(success)
    }
    fn havok_files(
        &mut self,
        cx: &TaskContext,
        files: &mut Vec<BinderFile>,
        model: &str,
        asset: &str,
        folder: &str,
    ) -> Result<()> {
        let mut convert = self.input.kind == ProjectType::DB_NT;
        let types = if convert {
            match collision::compendium(self.input, files) {
                Ok(types) => types,
                Err(e) => {
                    self.stage
                        .warnings
                        .push(format!("{model}: cannot decode Havok compendium, kept original files ({e})."));
                    convert = false;
                    None
                }
            }
        } else {
            None
        };
        let mut all = convert;
        for file in files.iter_mut() {
            let name = file.name.as_deref().unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            file.name = Some(rename(name, self.input.kind, self.output.kind, model, asset, folder));
            let hkx = lower.ends_with(".hkx") || lower.ends_with(".hkx.dcx");
            let changed = self.embedded(cx, file, model, asset, convert && hkx, types.as_ref())?;
            all &= !hkx || changed;
        }
        if all && types.is_some() {
            files.retain(|f| !f.name.as_deref().unwrap_or_default().to_ascii_lowercase().contains(".compendium"));
        }
        Ok(())
    }
    fn file(
        &mut self,
        cx: &TaskContext,
        file: &mut BinderFile,
        model: &str,
        asset: &str,
        materials: &mut Materials,
    ) -> Result<()> {
        let name = file.name.as_deref().unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        file.name = Some(rename(name, self.input.kind, self.output.kind, model, asset, ""));
        if lower.ends_with(".flver") {
            let mut flver = Flver2::from_bytes(&file.bytes)?;
            for node in &mut flver.nodes {
                node.name = replace(&node.name, model, asset);
            }
            materials.model(self.manifest, &mut flver, true)?;
            if self.output.kind == ProjectType::ER {
                geometry::normalize(&mut flver);
            }
            file.bytes = flver.to_bytes()?;
            let back = Flver2::from_bytes(&file.bytes)?;
            if back.meshes.len() != flver.meshes.len() || back.nodes.len() != flver.nodes.len() {
                return Err(AppError::invalid(format!("FLVER readback failed for {asset}.")));
            }
        } else if lower.ends_with(".anibnd") {
            let (mut inner, compression) = self.input.decode::<Bnd4>(&file.bytes)?;
            self.havok_files(cx, &mut inner.files, model, asset, "")?;
            let bytes = inner.to_bytes()?;
            file.bytes = if compression == DcxType::None { bytes } else { self.output.pack(cx, bytes, compression)? };
            self.stage.notes.push(format!("{model}: copied animations with renamed bones."));
        } else if lower.ends_with(".hkx") {
            self.embedded(cx, file, model, asset, self.input.kind == ProjectType::DB_NT, None)?;
        }
        Ok(())
    }
    pub fn modern(&mut self, cx: &TaskContext, materials: &mut Materials, models: &[&str]) -> Result<Names> {
        let groups = self.target.groups(900, self.output);
        let prefix = format!("{}{}-asset|", self.input.kind, self.output.kind).to_ascii_lowercase();
        let mut names = Names::new();
        for (i, &model) in models.iter().enumerate() {
            self.stage.flush();
            cx.progress(i, models.len())?;
            if asset_id(model).is_none() {
                self.stage.warnings.push(format!("Skipped non-AEG model {model}."));
                continue;
            }
            let Some(data) = self.input.optional(&path(model, ".geombnd.dcx"))? else {
                self.stage.warnings.push(format!("Missing source geometry for {model}."));
                continue;
            };
            let asset = self.manifest.asset(&groups, &prefix, model)?.to_ascii_uppercase();
            let (mut geometry, compression) = self.input.decode::<Bnd4>(&data)?;
            let mut files = std::mem::take(&mut geometry.files);
            for file in &mut files {
                cx.check()?;
                self.file(cx, file, model, &asset, materials)?;
            }
            self.save(cx, &path(&asset, ".geombnd.dcx"), &geometry, files, compression)?;
            for (suffix, folder) in [("_l.geomhkxbnd.dcx", r"hkx_L\"), ("_h.geomhkxbnd.dcx", r"hkx_H\")] {
                let Some(data) = self.input.optional(&path(model, suffix))? else { continue };
                let (mut binder, compression) = self.input.decode::<Bnd4>(&data)?;
                let mut files = std::mem::take(&mut binder.files);
                self.havok_files(cx, &mut files, model, &asset, folder)?;
                self.save(cx, &path(&asset, suffix), &binder, files, compression)?;
            }
            self.rows.asset(&asset, model)?;
            self.stage.notes.push(format!("{model} → {asset}"));
            names.insert(model.to_ascii_lowercase(), asset);
        }
        Ok(names)
    }
}

#[cfg(test)]
#[test]
fn changes_roots_and_fixed_width_bone_names_without_moving_the_rest() {
    use ProjectType::*;
    let (model, asset) = ("AEG001_002", "AEG900_010");
    let path = rename(r"sib\AEG001_002.flver", DB_NT, ER, model, asset, "");
    assert_eq!(path, r"N:\GR\data\INTERROOT_win64\asset\aeg\AEG900\AEG900_010\sib\AEG900_010.flver");
    let path = rename(&path, ER, NR, asset, "AEG902_011", "");
    assert_eq!(path, r"W:\CL\data\Target\INTERROOT_win64\asset\aeg\AEG902\AEG902_011\sib\AEG902_011.flver");
    let data = |s: &str| {
        format!("+{}+x", s.to_ascii_lowercase())
            .into_bytes()
            .into_iter()
            .chain(s.encode_utf16().flat_map(u16::to_le_bytes))
            .chain([0, 1, 2])
            .collect::<Vec<_>>()
    };
    let mut raw = data(model);
    assert!(rename_inside(&mut raw, model, asset).unwrap());
    assert_eq!(raw, data(asset));
    assert!(!rename_inside(&mut raw, model, asset).unwrap());
}
