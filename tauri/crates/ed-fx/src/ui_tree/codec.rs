//! Images for the textures that are imported (`FxResourceImport.cs`).

use sb_assets::tpf::DxgiFormat;
use sb_contract::{AppError, ProjectType, Result};
use sb_texture::{encode, suggest_format_byte, with_game_four_cc, EncodeRequest};

use crate::core::TextureCodec;

/// Makes textures as the Texture Editor does.
#[derive(Debug, Clone, Copy)]
pub struct GameTextures;

impl TextureCodec for GameTextures {
    fn encode(&self, file: &[u8], extension: &str, format: DxgiFormat) -> Result<Vec<u8>> {
        let request = EncodeRequest { format, ..EncodeRequest::default() };
        Ok(encode(file, extension, &request).map_err(|error| AppError::invalid(error.0))?.dds)
    }

    fn format_byte(&self, game: ProjectType, format: DxgiFormat) -> u8 {
        suggest_format_byte(&format!("{game:?}"), None, format, None)
    }

    fn with_game_names(&self, dds: Vec<u8>) -> Vec<u8> {
        with_game_four_cc(dds)
    }
}
