//! Start the same texture loads for the interactive model and an offscreen snapshot.
use crate::model_core::ModelContainer;
use sb_project::locators::textures;
use sb_render::resources::{Kind, Kinds, Load, LoadContext, LoadOptions};
use sb_settings::Settings;

pub(crate) fn textures(container: &ModelContainer, name: &str, context: &LoadContext, settings: &Settings) -> Load {
    let model = &settings.model_editor;
    let pool = &context.pool;
    let project = pool.project();
    let id = &container.name;
    let path = container.path.as_str().to_ascii_lowercase();
    let mut wanted = Vec::new();
    if let Some(map) = &container.map {
        if model.ModelEditor_TextureLoad_MapPieces {
            wanted.extend(textures::map_textures(project, map));
        }
    } else if path.starts_with("/chr/") {
        if model.ModelEditor_TextureLoad_Characters {
            wanted.push(textures::character_textures(project, id));
        }
    } else if path.starts_with("/parts/") {
        if model.ModelEditor_TextureLoad_Parts {
            wanted.push(textures::part_textures(id));
        }
    } else if model.ModelEditor_TextureLoad_Objects {
        wanted.push(textures::object_textures(id));
        if id.len() >= 6 && id.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("aeg")) {
            if let Some(group) = id.get(..6) {
                wanted.push(textures::asset_textures(group));
            }
        }
    }
    if model.ModelEditor_TextureLoad_Misc {
        wanted.push(textures::system_textures());
    }
    let options = LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(name.to_owned()), ..Default::default() };
    Load::all([pool.load_assets(&wanted, &options, false), pool.load_container(container.path.clone(), &options)])
}
