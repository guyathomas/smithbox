//! Convert and verify everything before opening a project edit. Revalidate every
//! destination after acquiring the complete set of files. One recovery journal covers
//! the MSB, binder pairs, resources, manifest and report.
use super::{
    game::Game,
    manifest::{asset_id, Manifest},
    pair::{PortPair, PortRequest},
    params::Plan,
};
use ed_havok::bank::SavedHavokBinder;
use ed_map::session::{MapLoads, MapSession};
use ed_material::bank::SavedMatbins;
use ed_model::model_core::{ModelBank, ModelList};
use ed_param::edit_core::HISTORY;
use ed_texture::bank::{ContainerKind, TextureBank};
use sb_contract::{AppError, Description, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::{
    project_model::{FileData, FileEntry, ProjectModel},
    vfs::{VfsPath, WriteOptions},
};
use sb_settings::Settings;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

#[derive(Default)]
pub struct Stage {
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    pub materials: Option<SavedMatbins>,
    pub(super) progress: super::report::Progress,
    files: BTreeMap<VfsPath, Vec<u8>>,
    owned: BTreeSet<String>,
    pub(super) merged_textures: BTreeSet<VfsPath>,
    havok: Vec<SavedHavokBinder>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortReport {
    pub report_path: String,
    pub files: usize,
    pub rows: usize,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn closed(p: &Project, map: &str) -> Result<()> {
    if p.parts.get::<MapSession>().is_ok_and(|maps| maps.find(map).is_some())
        || p.parts
            .get::<MapLoads>()
            .is_ok_and(|loads| loads.pending(&p.shared).iter().any(|(m, ..)| m.eq_ignore_ascii_case(map)))
    {
        return Err(AppError::conflict(format!("Unload {map} before porting into it.")));
    }
    Ok(())
}

fn manifest_path(pair: PortPair) -> String {
    format!("/.smithbox/port/{}.json", pair.id)
}
pub fn manifest(output: &Game, pair: PortPair) -> Result<Manifest> {
    output.project(&manifest_path(pair))?.map_or_else(|| Ok(Manifest::default()), |b| Manifest::read(&b))
}

impl Stage {
    pub fn for_manifest(manifest: &Manifest) -> Self {
        let mut stage = Self::default();
        stage.claim(manifest);
        stage
    }

    pub(super) fn claim(&mut self, manifest: &Manifest) {
        let assets =
            manifest.models.values().filter(|name| asset_id(name).is_some()).map(|name| name.to_ascii_lowercase());
        let textures = manifest.aet_ids.values().map(|id| format!("aet{:03}_{:03}", id / 1000, id % 1000));
        self.owned = assets.chain(textures).collect();
    }

    pub fn put(&mut self, output: &Game, path: &str, bytes: Vec<u8>) -> Result<()> {
        let path = VfsPath::new(path)?;
        if self.files.contains_key(&path) {
            return Err(AppError::conflict(format!("Two port results use {path}.")));
        }
        // A file may have been created since the directory scan. Only an
        // allocation from the previous manifest may replace an existing file.
        if path.key().starts_with("/asset/aeg/") || path.key().starts_with("/asset/aet/") {
            let stem = path.key().rsplit('/').next().and_then(|name| name.get(..10));
            if !stem.is_some_and(|name| self.owned.contains(name)) && output.exists(path.as_str()) {
                return Err(AppError::conflict(format!("A new port allocation would overwrite {path}.")));
            }
        }
        output.observe(&path)?;
        self.files.insert(path, bytes);
        Ok(())
    }
    pub fn havok(&mut self, path: &str, files: &[sb_containers::BinderFile]) -> Result<()> {
        self.havok.push(SavedHavokBinder::new(VfsPath::new(path)?, files));
        Ok(())
    }
    pub fn split(
        &mut self,
        output: &Game,
        header: &str,
        head: Vec<u8>,
        data: Vec<u8>,
        files: &[sb_containers::BinderFile],
    ) -> Result<()> {
        let start = header.strip_suffix("bhd").ok_or_else(|| AppError::invalid("Expected a split binder."))?;
        self.havok(header, files)?;
        self.put(output, header, head)?;
        self.put(output, &format!("{start}bdt"), data)
    }
    fn report(&mut self, output: &Game, pair: PortPair, request: &PortRequest) -> Result<String> {
        let path = super::report::path(pair, request, |file| Ok(output.project(file.as_str())?.is_some()))?;
        self.put(output, path.as_str(), self.transcript(None))?;
        Ok(output.files.root().join(path.relative()).display().to_string())
    }
    fn entries(&self, output: &Game) -> Vec<FileEntry> {
        let archive = output.files.root().file_name().unwrap_or_default().to_string_lossy();
        self.files
            .keys()
            .filter(|path| !path.key().starts_with("/.smithbox/"))
            .map(|path| {
                let mut parts = path.file_name().split('.');
                let name = parts.next().unwrap_or_default().to_owned();
                let extension = parts.next().unwrap_or_default().to_ascii_lowercase().into();
                FileData { path: path.clone(), name, extension, archive: archive.as_ref().into(), is_added: true }
                    .into()
            })
            .collect()
    }

    pub fn publish(
        &mut self,
        cx: &TaskContext,
        request: &PortRequest,
        pair: PortPair,
        output: &Game,
        mut manifest: Manifest,
        plan: Option<Plan>,
    ) -> Result<PortReport> {
        // A number in a legacy manifest establishes the allocation, but says
        // nothing about edits made in the Model or Texture Editor since then.
        // The MSB and shared binders merge individual records separately.
        for (path, bytes) in &self.files {
            let key = path.key();
            // MTD ports merge individual textures and check each replaced
            // member. A whole-file check would reject unrelated additions.
            if self.merged_textures.contains(path) {
                manifest.file_digests.remove(key);
                continue;
            }
            if !key.ends_with(".mapbnd.dcx") && !key.starts_with("/asset/aeg/") && !key.starts_with("/asset/aet/") {
                continue;
            }
            cx.check()?;
            let next = super::game::hex_digest(&Sha256::digest(bytes));
            if let Some(current) = output.observed_digest(path) {
                if current != next && manifest.file_digests.get(key) != Some(&current) {
                    return Err(AppError::conflict(format!(
                        "The project file {path} differs from the last verified port. Keep a copy of your changes and move the file out of the project before replacing it."
                    )));
                }
            }
            manifest.file_digests.insert(key.to_owned(), next);
        }
        let entries = self.entries(output);
        let rows = plan.as_ref().map_or(0, |p| p.rows.len());
        let count = entries.len();
        self.notes.push(format!("{count} project files. {rows} asset rows in the Param Editor."));
        self.put(
            output,
            &manifest_path(pair),
            serde_json::to_vec_pretty(&manifest).map_err(|e| AppError::invalid(e.to_string()))?,
        )?;
        let report_path = self.report(output, pair, request)?;
        let files = std::mem::take(&mut self.files);
        let paths = files.keys().cloned().collect::<Vec<_>>();
        let data = files.iter().map(|(path, bytes)| (path, bytes.as_slice())).collect::<Vec<_>>();
        cx.edit(|p| {
            p.take_back()?;
            closed(p, &request.target_map)?;
            if p.is_saving()
                || output.files.writes_redirected()
                || p.parts.get::<ProjectModel>()?.files.root() != output.files.root()
            {
                return Err(AppError::conflict("The project is changing or being saved. Run the port again."));
            }
            if let Some(materials) = &self.materials {
                materials.check(p)?;
            }
            for binder in &self.havok {
                binder.check(p)?;
            }
            let mut textures = Vec::new();
            for (path, bytes) in &data {
                if let Ok(bank) = p.parts.get::<ModelBank>() {
                    if let Some(c) = bank.container_at(path) {
                        if bank.docs().any(|d| d.container == c.id) {
                            return Err(AppError::conflict(format!("Close the model in {path} before porting.")));
                        }
                    }
                }
                if path.key().ends_with(".tpf.dcx") && p.parts.contains::<TextureBank>() {
                    let open = p.parts.get::<TextureBank>()?.find(path);
                    if open.is_some_and(|c| {
                        c.kind != ContainerKind::Loose || c.files().len() != 1 || p.documents().is_unsaved(c.doc)
                    }) {
                        return Err(AppError::conflict(format!("Save or discard changes to {path} before porting.")));
                    }
                    textures.push((*path, open.map(|_| output.decode(bytes)).transpose()?));
                }
            }
            let settings = p.shared.get::<Settings>();
            let options = WriteOptions {
                prev: settings.project.Project_Enable_Backup_Saves,
                backup: settings.project.Project_Enable_Comprehensive_Backups,
            };
            let reservation = output
                .files
                .try_reserve(&paths)
                .ok_or_else(|| AppError::conflict("Another editor is saving these files."))?;
            reservation.run(|| {
                // A different process can still replace an earlier path while
                // later files are being verified or the param rows are applied.
                let review = output.files.review_write(&paths)?;
                for path in &paths {
                    cx.check()?;
                    output.unchanged(path)?;
                }
                cx.check()?;
                let write = || output.files.write_reviewed(review, &data, &options);
                // An identical repeat still relies on the rows we checked. Validate
                // them again without creating an empty Param Editor undo step.
                if let Some(plan) = &plan {
                    plan.check(p)?;
                }
                if let Some(plan) = plan.filter(|plan| !plan.rows.is_empty()) {
                    p.group(
                        HISTORY,
                        Description::new(format!("Port {rows} asset rows for {}", request.target_map)),
                        |p| {
                            plan.apply(p)?;
                            write()
                        },
                    )?;
                } else {
                    write()?;
                }
                Ok::<(), AppError>(())
            })?;
            drop(reservation);

            // The disk write is final. A refresh problem belongs in the result,
            // never in a retryable write error.
            if let Some(materials) = self.materials.take() {
                if let Err(e) = materials.apply(p) {
                    self.warnings.push(format!("Reload the Material Editor: {e}"));
                }
            }
            if let Err(e) = SavedHavokBinder::apply_all(p, std::mem::take(&mut self.havok)) {
                self.warnings.push(format!("Reload the Havok Editor: {e}"));
            }
            if let Some(mut models) = p.parts.remove::<ModelBank>() {
                for entry in &entries {
                    let list = match entry.extension.as_ref() {
                        "mapbnd" => Some(ModelList::MapPieces),
                        "geombnd" => Some(ModelList::Assets),
                        "hkxbhd" => Some(ModelList::Collisions),
                        _ => None,
                    };
                    if let Some(list) = list {
                        let id = models.add_file(p, list, entry, output.kind);
                        models.note_save(id);
                    }
                }
                p.parts.insert(models);
            }
            if let Ok(project) = p.parts.get_mut::<ProjectModel>() {
                project.locator.add(entries);
            }
            for (path, tpf) in textures {
                if let Err(e) = TextureBank::replace_saved_tpf(p, path, tpf) {
                    self.warnings.push(format!("Reload the Texture Editor for {path}: {e}"));
                }
            }
            p.update_unsaved();
            self.saved(&report_path);
            Ok(PortReport {
                report_path,
                files: count,
                rows,
                notes: std::mem::take(&mut self.notes),
                warnings: std::mem::take(&mut self.warnings),
            })
        })
    }
}
