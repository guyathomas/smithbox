//! What is found by reading many files: the models that use each material, and the containers of each texture.
//!
//! Both scans run only when the user asks for them, as they take up to a minute. What they found is a part of the project,
//! [`MaterialUsage`] and [`TextureIndex`], and is kept in `.smithbox/Project/Material` for the next time.

mod cache;
mod export;
mod flver_names;
mod previews;
mod textures;
pub mod tpf_names;
mod usage;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{Bytes, Event, Project, Registry, Result, TaskContext};
use sb_project::project_model::{FileKind, ProjectModel};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::EDITOR;
use crate::edit::MaterialViews;

pub use export::{ExportMaterialTexture, ExportedMaterialTexture};
pub use previews::TexturePreviews;
pub use textures::{texture_name, FoundTexture, TextureIndex, TextureIndexState, TextureNames};
pub use usage::{MaterialUsage, MaterialUse, ModelMaterials, UsageState};

pub fn register(r: &mut Registry) {
    r.query("material/usage", |project, (): ()| Ok(project.parts.get::<MaterialUsage>()?.state()));
    r.task("material/usage/scan", |cx, (): ()| usage::scan(&cx));
    r.query("material/usage/of", |project, args: OfName| {
        Ok(project.parts.get::<MaterialUsage>()?.uses(&args.name).iter().map(|of| (**of).clone()).collect::<Vec<_>>())
    });
    r.query("material/usage/model", |project, args: OfName| {
        Ok(project.parts.get::<MaterialUsage>()?.model(&args.name).cloned())
    });

    r.query("material/textures", |project, (): ()| Ok(project.parts.get::<TextureIndex>()?.state()));
    r.task("material/textures/scan", |cx, (): ()| textures::scan(&cx));
    r.query("material/textures/search", |project, args: SearchTextures| {
        Ok(project.parts.get::<TextureIndex>()?.search(&args.text, args.start, args.count))
    });
    r.query("material/textures/find", find);
    r.task("material/textures/preview", |cx, args: PreviewTexture| {
        previews::preview(&cx, &args.name, args.size, args.reload).map(Bytes)
    });
    r.task("material/textures/export", |cx, args| export::export(&cx, &args));
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfName {
    pub name: String,
}

/// For the list to pick a texture from.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchTextures {
    pub text: String,
    /// The first one to give, of those that are found.
    pub start: usize,
    pub count: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PreviewTexture {
    pub name: String,
    /// The most pixels in either direction.
    pub size: u32,
    /// Reads the texture again.
    pub reload: bool,
}

/// What is known of a texture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextureState {
    pub name: String,
    /// The paths of the containers that have it.
    pub containers: Vec<String>,
    /// Shows it in the Texture Viewer. Null when it isn't known where it is.
    pub link: Option<String>,
}

/// Puts the result of a scan into the project and tells the views.
fn finish<R>(cx: &TaskContext, apply: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
    cx.edit(|project| {
        let result = apply(project)?;
        for (view, _) in project.parts.get::<MaterialViews>()?.open_views() {
            let (editor, project_id) = (EDITOR.to_owned(), project.id);
            project.emit(Event::ViewChanged(ViewChanged {
                project: project_id,
                editor,
                view,
                change: ViewChange::Filter,
            }));
        }
        Ok(result)
    })
}

/// `name` can be the path in a material.
fn find(project: &Project, args: OfName) -> Result<TextureState> {
    let name = texture_name(&args.name);
    let containers: Vec<_> = project.parts.get::<TextureIndex>()?.containers(name).map(str::to_owned).collect();
    let model = project.parts.get::<ProjectModel>()?;
    let link = containers.first().and_then(|container| {
        let list = |kind| model.locator.list(kind).iter();
        let mut entries = list(FileKind::Textures).chain(list(FileKind::PackedTextures));
        let entry = entries.find(|entry| entry.path.as_str() == container)?;
        Some(format!("texture/view/{}/{name}", entry.name))
    });
    Ok(TextureState { name: name.to_owned(), containers, link })
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use sb_contract::ProjectType;
    use sb_settings::Settings;
    use serde::Deserialize;

    use super::flver_names::material_paths;
    use super::tpf_names::{packed_files, texture_names};
    use crate::containers::Containers;

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Names {
        flvers: Vec<File>,
        tpfs: Vec<File>,
        packed: Vec<File>,
    }

    /// The names are null for a file that can't be read.
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct File {
        data: String,
        names: Option<Vec<String>>,
    }

    fn check(files: Vec<File>, read: impl Fn(&[u8]) -> Option<Vec<String>>) {
        assert!(files.iter().any(|file| file.names.is_some()) && files.iter().any(|file| file.names.is_none()));
        for (index, file) in files.iter().enumerate() {
            assert_eq!(read(&STANDARD.decode(&file.data).unwrap()), file.names, "{index}");
        }
    }

    #[test]
    fn names_in_files_are_those_of_csharp() {
        let names: Names = serde_json::from_str(include_str!("../../tests/fixtures/core/names.json")).unwrap();
        check(names.flvers, material_paths);
        check(names.tpfs, texture_names);
        let containers = Containers::new(ProjectType::ER, &Settings::default()).unwrap();
        check(names.packed, |data| {
            let files = packed_files(data, &containers)?;
            Some(files.into_iter().map(|file| file.name.unwrap_or_default()).collect())
        });
    }
}
