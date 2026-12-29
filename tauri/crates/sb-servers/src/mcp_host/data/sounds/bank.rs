use super::*;
use ed_sound::{
    backend::Place,
    ui::{actions, format_text},
};
use sb_contract::VanillaStatus;
use sb_settings::Localization;

fn find<'a>(files: &'a [BankFile], bank: &str) -> ToolResult<&'a BankFile> {
    let wanted = bank.replace('\\', "/");
    if let Some(file) = files
        .iter()
        .find(|file| file.path.as_str().trim_start_matches('/').eq_ignore_ascii_case(wanted.trim_start_matches('/')))
    {
        return Ok(file);
    }
    let found = files
        .iter()
        .filter(|file| file.name.eq_ignore_ascii_case(&wanted) || file.path.file_name().eq_ignore_ascii_case(&wanted))
        .collect::<Vec<_>>();
    match found.as_slice() {
        [file] => Ok(file),
        [] => Err(ToolError::new(format!("No sound bank '{bank}'. Use list_sound_banks."))),
        _ => {
            let names = found.iter().take(8).map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ");
            Err(ToolError::new(format!("'{bank}' matches {} banks; give the path: {names}", found.len())))
        }
    }
}

pub(super) fn with_bank<T>(
    c: &ToolCall,
    f: impl FnOnce(&Project, &Sounds, usize, &Arc<LoadedBank>) -> ToolResult<T>,
) -> ToolResult<T> {
    let name = c.trimmed("bank").ok_or_else(|| ToolError::new("A bank is required. Use list_sound_banks."))?;
    let (id, bank) = c.read(|p| Ok((p.id, find(&sounds(p)?.files().banks, name)?.id)))?;
    c.progress(&format!("Reading {name}"), None);
    let cx = TaskContext::detached(c.host(), Some(id));
    let loaded = backend::load_bank(&cx, bank)
        .map_err(|e| ToolError::new(format!("{name} could not be read: {}", e.message)))?;
    c.read_at(id, |p| {
        let editor = sounds(p)?;
        let index = editor.find_bank(bank)?;
        if !editor.loaded(index).is_some_and(|b| Arc::ptr_eq(b, &loaded)) {
            return Err(ToolError::new("This sound bank changed. Read it again."));
        }
        f(p, editor, index, &loaded)
    })
}

pub(super) fn get_sound_bank(c: &ToolCall) -> ToolResult<Value> {
    let offset = c.integer("offset");
    let take = c.limit("limit", 1000);
    let filter = c.text("filter").trim().to_lowercase();
    with_bank(c, |p, editor, index, bank| {
        let file = &editor.files().banks[index];
        let aliases = aliases(p)?;
        let words = p.shared.get::<Localization>();
        let label = |id: Option<SoundId>| id.and_then(|s| name_of_sound(aliases, s));
        let sounds = bank
            .sounds
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                matches(
                    &filter,
                    &[
                        &e.display_name(),
                        &e.media.to_string(),
                        &e.sound_id.map(|id| id.to_string()).unwrap_or_default(),
                        label(e.sound_id).unwrap_or_default(),
                        e.source_file.as_deref().unwrap_or_default(),
                    ],
                )
            })
            .collect::<Vec<_>>();
        let sound_count = sounds.len();
        let entries = sounds
            .into_iter()
            .skip(offset.max(0) as usize)
            .take(take)
            .map(|(i, e)| {
                let format = editor.format_of(index, e);
                let played_by = e.played_by.iter().take(8).map(|&n| bank.events[n].display_name()).collect::<Vec<_>>();
                let status = match editor.sound_status(index, bank, i) {
                    VanillaStatus::Unchanged | VanillaStatus::None => None,
                    s => Some(format!("{s:?}")),
                };
                json!({
                    "index":i,"mediaId":(e.media!=0).then_some(e.media),"name":e.display_name(),
                    "seconds":(format.seconds*1000.).round_ties_even()/1000.,
                    "channels":format.channels,"sampleRate":format.sample_rate,
                    "codec":(!format.codec.is_empty()).then_some(format.codec),
                    "streamed":e.is_streamed().then_some(true),"sound":e.sound_id.map(sound_name),
                    "alias":label(e.sound_id),"empty":matches!(e.place,Place::EmptySample{..}).then_some(true),
                    "playedBy":(!played_by.is_empty()).then_some(played_by),"status":status
                })
            })
            .collect::<Vec<_>>();
        let events = bank
            .events
            .iter()
            .filter(|e| {
                matches(
                    &filter,
                    &[
                        &e.display_name(),
                        &e.id.to_string(),
                        &e.sound_id.map(|id| id.to_string()).unwrap_or_default(),
                        label(e.sound_id).unwrap_or_default(),
                    ],
                )
            })
            .collect::<Vec<_>>();
        let event_count = events.len();
        let shown = events
            .into_iter()
            .take(take)
            .map(|e| {
                json!({
                    "id":e.id,"name":e.display_name(),"sound":e.sound_id.map(sound_name),
                    "alias":label(e.sound_id),"actions":actions(&words,e),
                    "sounds":(!e.sounds.is_empty()).then(||e.sounds.iter().take(8).collect::<Vec<_>>())
                })
            })
            .collect::<Vec<_>>();
        let format = bank.formats.iter().map(|f| format_text(&words, f)).collect::<Vec<_>>().join(", ");
        Ok(json!({
            "bank":file.name,"path":file.path.as_str(),"format":(!format.is_empty()).then_some(format),
            "soundCount":sound_count,"offset":offset,"sounds":entries,"eventCount":event_count,"events":shown
        }))
    })
}
