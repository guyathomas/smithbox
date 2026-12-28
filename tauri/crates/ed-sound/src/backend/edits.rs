//! Sounds that were replaced and aren't saved yet: `SoundEdits.cs`, `ReplaceSoundAction.cs` and `SoundImport.cs`.
//!
//! Elden Ring has some sounds in up to 37 banks, so a save rewrites every bank that has or plays the sound, and its
//! streamed file. Replacing sounds by the user's own is switched off in the C# program; what is left is to bring back the
//! sound of the game.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use indexmap::IndexMap;
use sb_contract::{
    Action, AppError, ChangedIds, Changes, Description, DocId, ErrorCode, HistoryId, Project, Result, SaveReport,
    TaskContext,
};
use sb_edit::{Edit, PendingFile};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Localization;
use sb_sound::{write_bank, WemHeader, WwiseBank, WwiseMediaReplacement};

use super::bank::{new_stamp, SoundFormat};
use super::files::SoundFiles;
use super::media_map::MediaKey;
use super::{announce, Sounds};

/// The new version of a sound.
#[derive(Debug)]
pub struct MediaEdit {
    /// The whole file.
    pub wem: Arc<[u8]>,
    /// What banks have for its codec.
    pub plugin_id: u32,
    /// Where it is from, for lists.
    pub label: String,
    /// The streamed file that it replaces.
    pub stream_path: Option<VfsPath>,
    /// It is the sound of the game.
    pub is_vanilla: bool,
    pub format: Option<SoundFormat>,
    pub(super) stamp: u64,
    /// The size of the streamed file before the first save that wrote it. Banks have it, also if that save failed.
    old_streamed_size: OnceLock<i32>,
}

/// All that isn't saved, in the order it was made.
#[derive(Default)]
pub(super) struct Edits(IndexMap<MediaKey, Arc<MediaEdit>>);

impl Edits {
    pub fn get(&self, key: &MediaKey) -> Option<&Arc<MediaEdit>> {
        self.0.get(key)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&MediaKey, &Arc<MediaEdit>)> {
        self.0.iter()
    }

    fn set(&mut self, key: &MediaKey, edit: Option<Arc<MediaEdit>>) {
        match edit {
            Some(edit) => _ = self.0.insert(key.clone(), edit),
            None => _ = self.0.shift_remove(key),
        }
    }
}

impl MediaEdit {
    fn new(wem: Arc<[u8]>, plugin_id: u32, label: String, stream_path: Option<VfsPath>) -> Self {
        let format = WemHeader::read(&wem)
            .as_ref()
            .map(|header| SoundFormat { is_approximate: false, ..SoundFormat::of(header) });
        Self {
            wem,
            plugin_id,
            label,
            stream_path,
            is_vanilla: true,
            format,
            stamp: new_stamp(),
            old_streamed_size: OnceLock::new(),
        }
    }

    fn old_streamed_size(&self, files: &SoundFiles, of: &ProjectFiles) -> Result<i32> {
        if let Some(size) = self.old_streamed_size.get() {
            return Ok(*size);
        }
        let old = self.stream_path.as_ref().map(|path| files.read_from(of, path)).transpose()?.flatten();
        let size = i32::try_from(old.map_or(0, |old| old.len()));
        let size = size.map_err(|_| AppError::unsupported("The streamed sound is too large"))?;
        Ok(*self.old_streamed_size.get_or_init(|| size))
    }
}

/// Sets or takes away the new version of one sound.
struct ReplaceSound {
    key: MediaKey,
    new: Option<Arc<MediaEdit>>,
    old: Option<Arc<MediaEdit>>,
    name: String,
}

impl ReplaceSound {
    fn set(&self, project: &mut Project, edit: Option<Arc<MediaEdit>>) -> Result<Changes> {
        let sounds = project.parts.get_mut::<Sounds>()?;
        sounds.edits.set(&self.key, edit);
        // Another version of what plays
        if sounds.player.has(|source| source.media.as_ref() == Some(&self.key)) {
            sounds.player.stop();
        }
        // Banks that aren't loaded have a mark, too
        let banks = sounds.files.media_map.get().map(|map| map.banks(&self.key)).unwrap_or_default();
        let mut ids: Vec<_> = banks.iter().map(|bank| sounds.files.banks[*bank].id).collect();
        ids.extend(sounds.sounds_of(&self.key));
        Ok(Changes { docs: sounds.docs(), ids: ChangedIds::These(ids), reveal: None })
    }
}

impl Action for ReplaceSound {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        if !redo {
            self.old = project.parts.get::<Sounds>()?.edits.get(&self.key).cloned();
        }
        self.set(project, self.new.clone())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.set(project, self.old.clone())
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

/// Replaces a sound by that of the game. It undoes an earlier save.
pub(super) fn revert(cx: &TaskContext, history: HistoryId, sound: u32) -> Result<()> {
    let (files, key, name, stream_path, bank, localization) = cx.read(|project| {
        let sounds = project.parts.get::<Sounds>()?;
        let (bank, loaded, index) = sounds.find_sound(sound)?;
        let sound = &loaded.sounds[index];
        if !sounds.files.can_edit() {
            return Err(AppError::unsupported("The sounds of this game can't be changed"));
        }
        let file = &sounds.files.banks[bank];
        let key = MediaKey { media: sound.media, language: file.language.clone() };
        let localization = project.shared.get::<Localization>();
        let stream_path = sound.stream_path().cloned();
        Ok((sounds.files.clone(), key, sound.display_name(), stream_path, file.path.clone(), localization))
    })?;

    let mut wem = stream_path.as_ref().map(|path| files.read_vanilla(path)).transpose()?.flatten();
    let mut plugin_id = None;
    if let Some(data) = files.read_vanilla(&bank)? {
        let bank = WwiseBank::read(&data)?;
        plugin_id = bank.sounds.iter().find(|sound| sound.source_id == key.media).map(|sound| sound.plugin_id);
        if wem.is_none() {
            let media = bank.in_bank_media.iter().find(|media| media.id == key.media && media.size > 0);
            wem = media.map(|media| media.data(&data)).transpose()?.map(Arc::from);
        }
    }
    let Some(wem) = wem else {
        return Err(AppError::not_found(localization.format("SOUND_Import_No_Vanilla", &[&name])));
    };
    let plugin_id = plugin_id.filter(|id| *id != 0).or_else(|| WemHeader::read(&wem)?.plugin_id()).unwrap_or(0);
    let label = localization.get("SOUND_Edit_Vanilla_Label").to_owned();
    let edit = MediaEdit::new(wem, plugin_id, label, stream_path);
    let name = format!("{}: {name}", localization.get("SOUND_Revert_Vanilla"));
    let action = ReplaceSound { key, new: Some(Arc::new(edit)), old: None, name };
    cx.edit(|project| project.execute(history, Box::new(action)).map(|_| ()))
}

/// Drops what isn't saved of a sound.
pub(super) fn discard(project: &mut Project, history: HistoryId, sound: u32) -> Result<()> {
    let sounds = project.parts.get::<Sounds>()?;
    let (bank, loaded, index) = sounds.find_sound(sound)?;
    let sound = &loaded.sounds[index];
    let key = MediaKey { media: sound.media, language: sounds.files.banks[bank].language.clone() };
    if sounds.edits.get(&key).is_none() {
        return Ok(());
    }
    let text = project.shared.get::<Localization>();
    let name = format!("{}: {}", text.get("SOUND_Replace_Discard"), sound.display_name());
    project.execute(history, Box::new(ReplaceSound { key, new: None, old: None, name })).map(|_| ())
}

/// The files that a save writes, as the C# lists them: paths, or the sounds until the banks that have them are known.
pub(super) fn unsaved_files(sounds: &Sounds, localization: &Localization) -> Vec<String> {
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |file: String| {
        if seen.insert(file.to_lowercase()) {
            files.push(file);
        }
    };
    for (key, edit) in sounds.edits.iter() {
        let banks = sounds.files.media_map.get().map(|map| map.banks(key));
        // Recovery asks what is unsaved before redirecting writes. A scan that
        // found no destination must not hide the only copy of a replacement.
        let Some(banks) = banks.filter(|banks| !banks.is_empty() || edit.stream_path.is_some()) else {
            add(localization.format("SOUND_Edits_Pending_Sound", &[&key.to_string(), &edit.label]));
            continue;
        };
        banks.iter().for_each(|bank| add(sounds.files.banks[*bank].path.as_str().to_owned()));
        if let Some(path) = &edit.stream_path {
            add(path.as_str().to_owned());
        }
    }
    files
}

/// Looks for the banks of all sounds if that wasn't done yet, which takes some seconds.
pub(super) fn find_banks(cx: &TaskContext) -> Result<()> {
    let (files, message) = cx.read(|project| {
        let text = project.shared.get::<Localization>();
        Ok((project.parts.get::<Sounds>()?.files.clone(), text))
    })?;
    if files.media_map.get().is_some() {
        return Ok(());
    }
    files.media_map(&|| cx.check(), &|done, all| {
        cx.message(message.format("SOUND_MediaMap_Progress", &[&done, &all]));
        let _ = cx.progress(done, all);
    })?;
    cx.edit(|project| {
        let docs = project.parts.get::<Sounds>()?.docs();
        // The banks get their marks
        announce(project, docs, ChangedIds::All);
        project.update_unsaved();
        Ok(())
    })
}

pub(super) fn save(cx: &TaskContext) -> Result<SaveReport> {
    if cx.read(|project| Ok(project.parts.get::<Sounds>()?.edits.0.is_empty()))? {
        return Ok(SaveReport::default());
    }
    find_banks(&cx.part(0.0, 0.5))?;
    let mut report = sb_edit::save(&cx.part(0.5, 1.0), pending_files)?;
    // What a save has to do beside its files has no name
    report.saved.retain(|name| !name.is_empty());
    Ok(report)
}

type WriteFile = Box<dyn FnOnce(&Saving, &sb_edit::SaveFiles) -> Result<()> + Send>;

/// What a save has to do. When all of it is done, the edits are saved.
struct Saving {
    files: Arc<SoundFiles>,
    edits: Vec<(MediaKey, Arc<MediaEdit>)>,
    /// Only for recovery. Each replacement without its own stream needs a whole WEM in at least one written bank.
    needs_bank: Vec<AtomicBool>,
    left: AtomicUsize,
}

fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let sounds = project.parts.get::<Sounds>()?;
    let files = &sounds.files;
    let map = files.media_map.get().ok_or_else(|| AppError::conflict("The sounds were loaded again meanwhile"))?;
    let edits: Vec<_> = sounds.edits.iter().map(|(key, edit)| (key.clone(), edit.clone())).collect();
    if edits.is_empty() {
        return Ok(Vec::new());
    }
    let mut by_bank: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, (key, _)) in edits.iter().enumerate() {
        map.banks(key).iter().for_each(|bank| by_bank.entry(*bank).or_default().push(index));
    }
    let streamed: Vec<_> = (0..edits.len()).filter(|index| edits[*index].1.stream_path.is_some()).collect();
    let languages: BTreeSet<_> = edits.iter().map(|(key, _)| key.language.as_str()).collect();
    let unread = map.unreadable.iter().map(|bank| &files.banks[*bank]);
    let unread: Vec<_> = unread.filter(|bank| languages.contains(bank.language.as_str())).collect();
    let warning = (!unread.is_empty()).then(|| {
        let paths = unread.iter().map(|bank| bank.path.as_str()).collect::<Vec<_>>().join(", ");
        project.shared.get::<Localization>().format("SOUND_Edits_Save_Unreadable_Banks", &[&unread.len(), &paths])
    });

    let doc = sounds.edits_doc;
    // A normal save drops edits no file needs, as in C#. A recovery save must account
    // for every replacement, even when some other sound in the same bank was written.
    let needs_bank = if files.files.writes_redirected() && streamed.len() < edits.len() {
        edits.iter().map(|(_, edit)| AtomicBool::new(edit.stream_path.is_none())).collect()
    } else {
        Vec::new()
    };
    let has_more = warning.is_some() || by_bank.is_empty() && streamed.is_empty() || !needs_bank.is_empty();
    let left = AtomicUsize::new(by_bank.len() + streamed.len() + usize::from(has_more));
    let saving = Arc::new(Saving { files: files.clone(), edits, needs_bank, left });
    let mut jobs = Vec::new();
    let mut add = |name: &str, paths, write: WriteFile| {
        let (writing, saved) = (saving.clone(), saving.clone());
        let job = PendingFile::new(name, vec![doc], paths, move |to| write(&writing, to));
        jobs.push(job.on_saved(move |project| {
            if saved.left.fetch_sub(1, Relaxed) == 1 {
                saved.finish(project);
            }
        }));
    };
    // The banks first: they need the size that the streamed files have until now
    for (bank, of_bank) in by_bank {
        let path = &files.banks[bank].path;
        let mut paths = vec![files.project_path(path)];
        paths.extend(
            of_bank.iter().filter_map(|edit| Some(files.project_path(saving.edits[*edit].1.stream_path.as_ref()?))),
        );
        add(path.as_str(), paths, Box::new(move |saving, to| saving.write_bank(bank, &of_bank, to)));
    }
    for index in streamed {
        if let Some(path) = saving.edits[index].1.stream_path.clone() {
            let target = files.project_path(&path);
            let write = move |saving: &Saving, to: &sb_edit::SaveFiles| to.write(&target, &saving.edits[index].1.wem);
            add(path.as_str(), vec![files.project_path(&path)], Box::new(write));
        }
    }
    if has_more {
        let check = move |saving: &Saving, to: &sb_edit::SaveFiles| {
            warning.into_iter().for_each(|warning| to.warn(warning));
            if let Some(index) = saving.needs_bank.iter().position(|needed| needed.load(Relaxed)) {
                let key = &saving.edits[index].0;
                return Err(AppError::not_found(format!("No bank could recover sound {key}")));
            }
            Ok(())
        };
        add("", Vec::new(), Box::new(check));
    }
    Ok(jobs)
}

impl Saving {
    /// Starts from the bank as it is in the project now, so that what was saved before stays.
    fn write_bank(&self, bank: usize, edits: &[usize], to: &sb_edit::SaveFiles) -> Result<()> {
        let path = &self.files.banks[bank].path;
        let mut new = HashMap::new();
        for (key, edit) in edits.iter().map(|edit| &self.edits[*edit]) {
            let old_streamed_size = edit.old_streamed_size(&self.files, to.files())?;
            new.insert(
                key.media,
                WwiseMediaReplacement { wem: &edit.wem, plugin_id: edit.plugin_id, old_streamed_size },
            );
        }
        let data = self.files.read_from(to.files(), path)?;
        let data = data.ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("{} is gone", path.as_str())))?;
        let written = write_bank(&data, &new)?;
        if !written.changed() {
            return Ok(());
        }
        to.write(&self.files.project_path(path), &written.bytes)?;
        // The index may be stale. A bank can have only a reference to a sound,
        // or just its prefix, even when the writer patched that sound's metadata.
        if !self.needs_bank.is_empty() && edits.iter().any(|&index| self.needs_bank[index].load(Relaxed)) {
            let bank = WwiseBank::read(&written.bytes)?;
            for &index in edits {
                let (key, edit) = &self.edits[index];
                for media in bank.in_bank_media.iter().filter(|media| media.id == key.media) {
                    if media.data(&written.bytes)? == edit.wem.as_ref() {
                        self.needs_bank[index].store(false, Relaxed);
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Every file is written: what was saved isn't an edit any more, and the banks are read again when they are needed. An
    /// edit that was made during the save stays.
    fn finish(&self, project: &mut Project) {
        let Ok(sounds) = project.parts.get_mut::<Sounds>() else { return };
        if !Arc::ptr_eq(&sounds.files, &self.files) {
            return;
        }
        let Some(map) = self.files.media_map.get() else { return };
        let mut banks = BTreeSet::new();
        for (key, edit) in &self.edits {
            banks.extend(map.banks(key));
            if sounds.edits.get(key).is_some_and(|now| Arc::ptr_eq(now, edit)) {
                sounds.edits.set(key, None);
            }
        }
        let (mut docs, edits_doc) = (sounds.docs(), sounds.edits_doc);
        for bank in banks {
            sounds.unload_bank(bank);
            docs.push(DocId(self.files.banks[bank].id));
        }
        announce(project, docs, ChangedIds::All);
        // They would bring back what the files had before
        if let Err(error) = project.drop_touching(edits_doc) {
            tracing::error!("The history of the sounds stays: {error}");
        }
    }
}

/// The documents of the sounds, for `Changes`.
impl Sounds {
    pub(super) fn docs(&self) -> Vec<DocId> {
        vec![self.edits_doc, self.list]
    }
}
