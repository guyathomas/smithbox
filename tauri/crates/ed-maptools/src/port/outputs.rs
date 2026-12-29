//! Shared MATBIN and texture writes. Use the existing target binder as the donor,
//! including its flags and compression settings. Verify the encoded files before
//! staging the transaction.
use super::{
    ernr::materials::{Materials, BINDERS},
    game::{leaf, Game},
    manifest::Manifest,
    pieces::{Pieces, Product},
    stage::Stage,
    textures,
};
use ed_material::bank::SavedMatbins;
use sb_assets::Tpf;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::SoulsFile;
use sb_project::vfs::VfsPath;
use std::collections::{BTreeMap, BTreeSet};

fn merge(binder: &mut Bnd4, product: &Product, modern: bool, manifest: &mut Manifest) -> Result<(usize, usize)> {
    let Some(sample) = binder.files.first() else { return Err(AppError::invalid("Empty allmaterial binder.")) };
    let (flags, inner) = (sample.flags, sample.compression_type);
    let stems = product.matbins.values().map(|v| v.name.to_lowercase()).collect::<BTreeSet<_>>();
    if stems.len() != product.matbins.len() {
        return Err(AppError::conflict("Multiple ported MATBINs have the same name."));
    }
    let before = binder.files.len();
    let mut existing = BTreeMap::new();
    for (i, file) in binder.files.iter().enumerate() {
        let Some(name) = file.name.as_deref().filter(|s| s.to_ascii_lowercase().ends_with(".matbin")) else {
            continue;
        };
        let stem = leaf(name).to_lowercase();
        if stems.contains(&stem) && existing.insert(stem, i).is_some() {
            return Err(AppError::conflict(format!("Ambiguous material {name} in the allmaterial binder.")));
        }
    }
    let mut next = binder.files.iter().map(|f| f.id).max().unwrap_or(-1);
    let mut items = product.matbins.values().collect::<Vec<_>>();
    items.sort_by_cached_key(|m| m.name.to_lowercase());
    for item in items {
        let bytes = item.material.to_bytes()?;
        let previous = existing.get(&item.name.to_lowercase()).map(|&i| &mut binder.files[i]);
        manifest.binder_member(BINDERS[0], &item.binder, previous.as_deref(), &bytes)?;
        if let Some(previous) = previous {
            // Keep the file's ID, compression, order and flags.
            previous.bytes = bytes;
            continue;
        }
        next = next.checked_add(1).ok_or_else(|| AppError::invalid("Out of material IDs."))?;
        let mut file = BinderFile::new(flags, next, Some(item.binder.clone()), bytes);
        if modern {
            file.compression_type = inner;
        }
        binder.files.push(file);
    }
    Ok((before - existing.len(), existing.len()))
}
fn check(binder: &Bnd4, product: &Product) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for f in &binder.files {
        if !ids.insert(f.id) || !names.insert(f.name.as_deref().unwrap_or_default().to_lowercase()) {
            return Err(AppError::invalid("Duplicate file name or ID in the allmaterial binder."));
        }
    }
    if product.matbins.values().any(|m| !names.contains(&m.binder.to_lowercase())) {
        return Err(AppError::invalid("Missing ported MATBIN in the allmaterial binder."));
    }
    Ok(())
}
impl Stage {
    pub fn matbins(
        &mut self,
        cx: &TaskContext,
        output: &Game,
        product: &Product,
        modern: bool,
        manifest: &mut Manifest,
    ) -> Result<()> {
        self.warnings.extend(product.warnings.iter().cloned());
        self.notes.extend(product.counts.iter().map(|(rule, n)| format!("Material rule {rule}: {n}")));
        self.notes.extend(product.notes.iter().map(|(s, n)| format!("{s} ({n})")));
        if product.matbins.is_empty() {
            return Ok(());
        }
        let path = BINDERS[0];
        let (mut binder, compression) = output.decode::<Bnd4>(&output.read(path)?)?;
        let (kept, replaced) = merge(&mut binder, product, modern, manifest)?;
        let bytes = output.pack(cx, binder.to_bytes()?, compression)?;
        drop(binder);
        let (back, _) = output.decode::<Bnd4>(&bytes)?;
        check(&back, product)?;
        self.notes.push(format!("allmaterial: {kept} kept + {} ported ({replaced} replaced).", product.matbins.len()));
        self.materials = Some(SavedMatbins::read(VfsPath::new(path)?, back.files)?);
        self.put(output, path, bytes)
    }
    pub fn legacy_textures(
        &mut self,
        cx: &TaskContext,
        input: &Game,
        output: &Game,
        id: &str,
        pieces: &mut Pieces,
        manifest: &mut Manifest,
    ) -> Result<()> {
        let jobs = &pieces.product.jobs;
        if jobs.is_empty() {
            return Ok(());
        }
        let found = pieces.textures.find_missing(cx, input, id, jobs.values().flat_map(|job| job.names()))?;
        self.notes.push(format!("{} textures found in other areas.", found.len()));
        let (template, compression) = textures::template(output)?;
        let groups = textures::groups(jobs)?;
        let mut count = 0;
        for (i, (container, jobs)) in groups.iter().enumerate() {
            self.flush();
            cx.progress(i, groups.len())?;
            let mut package = textures::build(&template, &pieces.config, &pieces.textures, jobs)?;
            self.warnings.append(&mut package.warnings);
            if package.full.textures.is_empty() {
                continue;
            }
            package.keep(output, container, manifest)?;
            let full = output.pack(cx, package.full.to_bytes()?, compression)?;
            let low = output.pack(cx, package.low.to_bytes()?, compression)?;
            count += package.check(&output.decode::<Tpf>(&full)?.0, &output.decode::<Tpf>(&low)?.0)?;
            for (low, bytes) in [(false, full), (true, low)] {
                let path = textures::aet_path(container, low)?;
                self.put(output, &path, bytes)?;
                self.merged_textures.insert(VfsPath::new(&path)?);
            }
        }
        self.notes.push(format!("{count} textures verified, including low-detail mips."));
        Ok(())
    }
    pub fn modern_textures(
        &mut self,
        cx: &TaskContext,
        input: &Game,
        output: &Game,
        materials: &mut Materials,
    ) -> Result<()> {
        let count = materials.textures(cx, input, |path, package| {
            let bytes = output.pack(cx, package.to_bytes()?, DcxType::DcxKrak)?;
            let (read, _) = output.decode::<Tpf>(&bytes)?;
            if read.textures.len() != package.textures.len()
                || read.textures.iter().zip(&package.textures).any(|(a, b)| a.name != b.name || a.bytes != b.bytes)
            {
                return Err(AppError::invalid(format!("Texture readback failed for {path}.")));
            }
            self.put(output, path, bytes)
        })?;
        self.notes.push(format!("{count} AET containers written."));
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn repeat_matbin_merge_preserves_other_entries_and_refuses_unknown_or_edited_materials() {
    use super::pieces::material::Generated;
    use sb_assets::matbin::Matbin;
    let original = include_bytes!("../../tests/fixtures/port/stone.matbin");
    let item = Generated {
        name: "stone".into(),
        binder: r"map\stone.matbin".into(),
        material: Matbin::from_bytes(original).unwrap(),
        shader: String::new(),
    };
    let mut product = Product::default();
    product.matbins.insert(item.name.clone(), item);
    let mut binder = Bnd4::default();
    binder.files.push(BinderFile {
        name: Some(r"other\unrelated.matbin".into()),
        id: 6,
        bytes: vec![3],
        ..Default::default()
    });
    let mut manifest = Manifest::default();
    assert_eq!(merge(&mut binder, &product, false, &mut manifest).unwrap(), (1, 0));
    assert_eq!(binder.files[1].bytes, original.to_vec());
    // A legacy C# manifest may adopt the identical member, including its original ID.
    binder.files[1].id = 99;
    let mut legacy = Manifest::default();
    assert_eq!(merge(&mut binder, &product, true, &mut legacy).unwrap(), (1, 1));
    assert_eq!(legacy.member_digests, manifest.member_digests);
    let mut prior = Manifest::read(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    product.matbins.get_mut("stone").unwrap().material.source_path.push('2');
    binder.files[0].bytes.push(42);
    let other = binder.files[0].clone();
    let conflict = |binder: &mut Bnd4, manifest: &mut Manifest| {
        let before = binder.files.clone();
        let err = merge(binder, &product, true, manifest).unwrap_err();
        assert_eq!(err.code, sb_contract::ErrorCode::Conflict);
        assert_eq!(binder.files, before);
    };
    conflict(&mut binder, &mut Manifest::default());
    merge(&mut binder, &product, true, &mut prior).unwrap();
    assert_ne!(prior.member_digests, manifest.member_digests);
    assert_eq!(binder.files[0], other);
    assert_eq!(binder.files[1].id, 99);
    binder.files[1].bytes.push(1);
    conflict(&mut binder, &mut prior);
    binder.files[1].bytes.pop();
    binder.files[1].name = Some(r"different\stone.matbin".into());
    conflict(&mut binder, &mut prior);
    binder.files.push(BinderFile { name: Some(r"map\stone.matbin".into()), id: 100, ..Default::default() });
    conflict(&mut binder, &mut prior);
}
