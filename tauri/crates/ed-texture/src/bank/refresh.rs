//! Refresh loose texture containers replaced by a map port. Each open file
//! keeps its ID. Matching occurrences of a texture name keep theirs too.
use super::{ContainerFile, ContainerKind, TextureBank, TpfContent};
use crate::edit::TextureViews;
use sb_assets::Tpf;
use sb_containers::DcxType;
use sb_contract::{AppError, Project, Result};
use sb_edit::{Edit, Replaced};
use sb_project::vfs::VfsPath;
use std::collections::{HashMap, VecDeque};

impl TextureBank {
    /// Call under the publication lock, after checking the open container is clean.
    /// An unopened TPF only needs the generation and ownership change.
    pub fn replace_saved_tpf(project: &mut Project, path: &VfsPath, next: Option<(Tpf, DcxType)>) -> Result<()> {
        let Ok(bank) = project.parts.get::<Self>() else { return Ok(()) };
        let Some(container) = bank.find(path) else {
            project.parts.get_mut::<Self>()?.refresh_saved_textures(path, &HashMap::new());
            return Ok(());
        };
        if container.kind != ContainerKind::Loose
            || project.is_saving()
            || project.documents().is_unsaved(container.doc)
        {
            return Err(AppError::conflict(format!("Cannot replace the open texture container {path}.")));
        }
        let (tpf, compression) = next.ok_or_else(|| AppError::conflict("An open texture was not read."))?;
        let file = container.files().first().ok_or_else(|| AppError::invalid("Missing TPF in loose container."))?;
        let mut old = HashMap::<String, VecDeque<u32>>::new();
        if let Some(before) = file.tpf() {
            for (id, t) in before.textures() {
                old.entry(t.name.to_ascii_lowercase()).or_default().push_back(id);
            }
        }
        let ids = tpf
            .textures
            .iter()
            .map(|t| {
                old.get_mut(&t.name.to_ascii_lowercase())
                    .and_then(VecDeque::pop_front)
                    .unwrap_or_else(|| project.new_id())
            })
            .collect::<Vec<_>>();
        let (id, doc) = (file.id, container.doc);
        let reset: Vec<_> = project
            .parts
            .get::<TextureViews>()
            .ok()
            .into_iter()
            .flat_map(TextureViews::open_views)
            .filter(|(_, v)| v.tpf() == Some(id) && v.texture().is_some_and(|n| !ids.contains(&n)))
            .map(|(n, _)| n)
            .collect();
        let content = TpfContent::new(tpf, ids, compression);
        let changed = ContainerFile::new(id, file.name.to_string(), file.number, Some(file), content);
        project.replace(&[doc], |p| {
            let bank = p.parts.get_mut::<Self>()?;
            let Some(c) = bank.containers.iter_mut().find(|c| c.doc == doc) else { return Err(super::gone()) };
            c.files_mut()[0] = changed;
            c.saved(&c.clone(), std::iter::empty());
            c.is_own = true;
            bank.generation = bank.generation.wrapping_add(1);
            bank.version = bank.version.wrapping_add(1);
            bank.own.insert(path.key().to_string());
            bank.gone_textures.retain(|_, (file, _)| *file != id);
            bank.gone_files.retain(|_, (d, _)| *d != doc);
            Ok(Replaced::AsSaved)
        })?;
        for view in reset {
            TextureViews::select_tpf(project, view, id)?;
        }
        TextureViews::refresh(project);
        Ok(())
    }
}
