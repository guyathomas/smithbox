use super::*;
use backend::{file_name, Sound};
use sb_contract::InFile;
use sb_settings::{stage_file, stage_with};
use std::io::{Read, Write};
use std::path::Path;

fn index(sounds: &[Sound], given: &str) -> Option<usize> {
    sounds.iter().position(|s| s.display_name().eq_ignore_ascii_case(given)).or_else(|| {
        let id = given.parse::<u32>().ok()?;
        sounds
            .iter()
            .position(|s| s.media != 0 && s.media == id)
            .or_else(|| ((id as usize) < sounds.len()).then_some(id as usize))
    })
}

pub(super) fn export_sound(c: &ToolCall) -> ToolResult<Value> {
    c.require_file_access()?;
    let path = c.trimmed("path").ok_or_else(|| ToolError::new("A path is required: a folder, or a file path."))?;
    let extension = match c.text("format").trim().to_lowercase().as_str() {
        "" | "wav" => "wav",
        "wem" => "wem",
        _ => return Err(ToolError::new("format must be wav or wem.")),
    };
    let (project, bank, name, stem, source, decoder) = bank::with_bank(c, |p, editor, i, bank| {
        let file = &editor.files().banks[i];
        let given = c.given("sound").ok_or_else(|| ToolError::new("A sound is required. Use get_sound_bank."))?.trim();
        let index = index(&bank.sounds, given)
            .ok_or_else(|| ToolError::new(format!("{} has no sound '{given}'. Use get_sound_bank.", file.name)))?;
        let sound = &bank.sounds[index];
        if extension == "wem" && (!sound.can_play() || file.kind != BankKind::Wwise) {
            return Err(ToolError::new("Only Wwise sounds can be exported as wem."));
        }
        let source = editor
            .source(i, bank, index)
            .ok_or_else(|| ToolError::new(format!("{} has no audio to export.", sound.display_name())))?;
        Ok((
            p.id,
            file.name.clone(),
            sound.display_name(),
            file_name(sound, index, file.kind),
            source,
            editor.player().decoder().clone(),
        ))
    })?;
    let target = Path::new(path);
    let path = if target.is_dir() { target.join(format!("{stem}.{extension}")) } else { target.to_owned() };
    let dest = std::path::absolute(&path).in_file(&path)?;
    let folder = dest.parent().ok_or_else(|| ToolError::new("The export path does not name a file."))?;
    if !folder.is_dir() {
        return Err(ToolError::new(format!("The folder '{}' doesn't exist.", folder.display())));
    }
    c.require_file_access()?;
    c.progress(&format!("Exporting {name}"), None);
    let mut bytes = 0;
    let staged = if extension == "wem" {
        let data = source.data.read()?;
        bytes = data.len();
        stage_file(&dest, &data)?
    } else {
        decoder.check().map_err(|_| {
            ToolError::new("vgmstream isn't installed with this Smithbox, so wav can't be decoded. Use wem.")
        })?;
        let mut input = decoder
            .decode(&source)
            .map_err(|e| ToolError::new(format!("{name} could not be exported: {}", e.message)))?;
        stage_with(&dest, |file| {
            let mut chunk = vec![0; 64 * 1024];
            loop {
                if c.is_cancelled() {
                    return Err(AppError::cancelled());
                }
                let n = input.read(&mut chunk).in_file(&dest)?;
                if n == 0 {
                    break;
                }
                file.write_all(&chunk[..n]).in_file(&dest)?;
                bytes += n;
            }
            Ok(())
        })?
    };
    if bytes == 0 {
        return Err(ToolError::new(format!("{name} could not be exported. Check get_recent_logs.")));
    }
    source::publish(c, project, staged)?;
    Ok(json!({"bank":bank,"sound":name,"written":dest.display().to_string(),"bytes":bytes}))
}
