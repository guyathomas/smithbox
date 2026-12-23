//! Finding the effects and resources in the binders. That takes seconds, because the binders have to be decompressed whole:
//! up to hundreds of MB in Elden Ring.

use super::binders::{classify, read_order, FileKind, SfxReader};
use super::changes::open_doc;
use super::entry::{sorted, BinderRef, FxEntry, LoadState, RecordState, ResourceList};
use super::files::read_options;
use super::loading::failure;
use super::{fxr3_stem, text, FxBank, GameFormat, Packed, ResourceIndex, ResourceKind};
use parking_lot::{Condvar, Mutex};
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Project, Result, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::{AliasType, FileEntry, FileKind as ListKind, ProjectModel};
use sb_project::vfs::{FileSystem, Text, VfsPath};
use sb_settings::Settings;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;

/// How many bytes of binders may be in memory at a time. A single larger one is read alone.
const MEMORY: usize = 768 << 20;

/// Finds the effects of the project and puts them in the bank, which must be [loaded](super::load). Does nothing if they
/// are there already. The progress is in binders. One that can't be read is in the log, and the others are used; after a
/// cancellation the bank is as before.
pub fn index(cx: &TaskContext) -> Result<()> {
    let Some(source) = cx.read(Source::new)? else { return Ok(()) };
    let binders = read_order(source.model.locator.list(ListKind::Effects), source.format.is_ffx());
    let found = source.read_all(&binders, cx)?;
    let found = Found::merge(found, &source.format);
    let count = found.effects.len();
    let mut found = Some(found);
    let is_placed = cx.edit(|project| {
        let bank = project.parts.get::<FxBank>()?;
        // It was loaded again meanwhile, or another task was faster
        if bank.is_indexed || !Arc::ptr_eq(&bank.format, &source.format) {
            return Ok(false);
        }
        let found = found.take().ok_or_else(|| AppError::internal("Effects were found twice"))?;
        place(project, found, &binders)?;
        Ok(true)
    })?;
    if is_placed {
        tracing::info!("{}", (source.text)("FX_Data_Indexed", &[&count.to_string(), &binders.len().to_string()]));
    }
    Ok(())
}

/// What reading needs, so that it holds no lock.
struct Source {
    model: ProjectModel,
    format: Arc<GameFormat>,
    options: ReadOptions,
    text: Text,
}

impl Source {
    /// None if the index is there.
    fn new(project: &Project) -> Result<Option<Self>> {
        let bank = project.parts.get::<FxBank>()?;
        Ok((!bank.is_indexed).then_some(Self::of(project)?))
    }

    fn of(project: &Project) -> Result<Self> {
        let bank = project.parts.get::<FxBank>()?;
        let model = project.parts.get::<ProjectModel>()?.clone();
        let options = read_options(model.descriptor.project_type, &project.shared.get::<Settings>());
        Ok(Self { model, format: bank.format.clone(), options, text: bank.text.clone() })
    }

    /// In the order of the binders, whichever is ready first.
    fn read_all(&self, binders: &[FileEntry], cx: &TaskContext) -> Result<Vec<InBinder>> {
        let threads = thread::available_parallelism().map_or(1, usize::from).clamp(1, 8).min(binders.len());
        let gate = Gate::new(MEMORY);
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let run = || -> Result<Vec<(usize, InBinder)>> {
            let mut found = Vec::new();
            while let Some((index, binder)) =
                Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, binders.get(i)?)))
            {
                cx.check()?;
                found.push((index, self.read_or_log(binder, &gate)));
                cx.progress(done.fetch_add(1, Ordering::Relaxed) + 1, binders.len())?;
            }
            Ok(found)
        };
        let mut found = thread::scope(|scope| {
            let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
            let mut found = run();
            for other in others {
                let more = other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                found = found.and_then(|mut found| {
                    found.extend(more?);
                    Ok(found)
                });
            }
            found
        })?;
        found.sort_unstable_by_key(|(index, _)| *index);
        Ok(found.into_iter().map(|(_, found)| found).collect())
    }

    fn read_or_log(&self, binder: &FileEntry, gate: &Gate) -> InBinder {
        let read = self.read(binder, gate);
        read.unwrap_or_else(|error| {
            self.log(&binder.path, &error);
            InBinder::new(binder.clone())
        })
    }

    fn log(&self, binder: &VfsPath, error: &AppError) {
        let message = (self.text)("FX_Data_Failed_Index_Binder", &[binder.as_str()]);
        tracing::error!("{message}: {error} {}", error.details.as_deref().unwrap_or_default());
    }

    fn read(&self, binder: &FileEntry, gate: &Gate) -> Result<InBinder> {
        let files = &self.model.files;
        // Only a binder that the project has can differ from the game's
        let game = match files.project().exists(&binder.path) {
            true => self.read_game_copies(&binder.path, gate),
            false => GameCopies::Same,
        };
        let mut found = InBinder::new(binder.clone());
        // The lists have files that some versions of a game don't
        let Some((data, _pass)) = gate.read(files.fs(), &binder.path)? else { return Ok(found) };
        let reader = SfxReader::open(data, self.format.is_ffx(), &self.options)?;
        for file in reader.files() {
            let name: Arc<str> = file.name.as_deref().unwrap_or_default().into();
            let resource = |kind, key| (kind, key, name.clone());
            match classify(&name, self.format.extension()) {
                FileKind::EffectTable => found.has_table = true,
                FileKind::ResourceList(stem) => match reader.read(file) {
                    Ok(content) => _ = found.lists.insert(text::fold(&stem), (*content).into()),
                    Err(error) => self.log(&binder.path, &error.into()),
                },
                FileKind::Texture(key) => found.resources.push(resource(ResourceKind::Texture, key)),
                FileKind::Model(key) => found.resources.push(resource(ResourceKind::Model, key)),
                FileKind::Animation(key) => found.resources.push(resource(ResourceKind::Animation, key)),
                FileKind::Effect(id) => match reader.read(file) {
                    Ok(bytes) => {
                        let content = Packed::new(&bytes);
                        let (vanilla, vanilla_packed) = game.compare(&name, &content);
                        found.effects.push(FoundEffect { id, name, content, vanilla, vanilla_packed });
                    }
                    // The others in the binder may still be good
                    Err(error) => self.log(&binder.path, &error.into()),
                },
                FileKind::Other => {}
            }
        }
        Ok(found)
    }

    fn read_game_copies(&self, path: &VfsPath, gate: &Gate) -> GameCopies {
        let read = || -> Result<HashMap<String, Packed>> {
            let mut copies = HashMap::new();
            let Some((data, _pass)) = gate.read(self.model.files.vanilla(), path)? else { return Ok(copies) };
            let reader = SfxReader::open(data, self.format.is_ffx(), &self.options)?;
            for file in reader.files() {
                let name = file.name.as_deref().unwrap_or_default();
                if text::ends_with(name, self.format.extension()) {
                    copies.insert(text::fold(name), Packed::new(&reader.read(file)?));
                }
            }
            Ok(copies)
        };
        read().map_or_else(
            |error| {
                self.log(path, &error);
                GameCopies::Unknown
            },
            GameCopies::Effects,
        )
    }
}

/// The game's copy of a binder, to compare with.
enum GameCopies {
    /// The project doesn't have the binder, so it is the game's.
    Same,
    /// By their names in upper case.
    Effects(HashMap<String, Packed>),
    /// It can't be read.
    Unknown,
}

impl GameCopies {
    fn compare(&self, name: &str, content: &Packed) -> (VanillaStatus, Option<Packed>) {
        let copies = match self {
            Self::Same => return (VanillaStatus::Unchanged, None),
            Self::Unknown => return (VanillaStatus::NoVanilla, None),
            Self::Effects(copies) => copies,
        };
        match copies.get(&text::fold(name)) {
            None => (VanillaStatus::Added, None),
            Some(copy) if copy == content => (VanillaStatus::Unchanged, None),
            Some(copy) => (VanillaStatus::Modified, Some(copy.clone())),
        }
    }
}

/// What a binder has.
struct InBinder {
    binder: FileEntry,
    effects: Vec<FoundEffect>,
    /// With the name in the index and the full one.
    resources: Vec<(ResourceKind, String, Arc<str>)>,
    /// By the stem of the effect in upper case.
    lists: HashMap<String, Arc<[u8]>>,
    has_table: bool,
}

struct FoundEffect {
    id: i32,
    name: Arc<str>,
    content: Packed,
    vanilla: VanillaStatus,
    vanilla_packed: Option<Packed>,
}

impl InBinder {
    fn new(binder: FileEntry) -> Self {
        Self { binder, effects: Vec::new(), resources: Vec::new(), lists: HashMap::new(), has_table: false }
    }
}

/// What all binders have together.
#[derive(Default)]
struct Found {
    /// The versions of each effect.
    effects: BTreeMap<i32, Vec<NewVersion>>,
    textures: ResourceIndex,
    models: ResourceIndex,
    animations: ResourceIndex,
    table_binders: Vec<FileEntry>,
}

struct NewVersion {
    stem: String,
    binders: Vec<BinderRef>,
    content: Packed,
    vanilla: VanillaStatus,
    vanilla_packed: Option<Packed>,
    resource_list: Option<Arc<[u8]>>,
}

impl Found {
    fn merge(binders: Vec<InBinder>, format: &GameFormat) -> Self {
        let mut found = Self::default();
        for InBinder { binder, effects, resources, lists, has_table } in binders {
            if has_table {
                found.table_binders.push(binder.clone());
            }
            for (kind, key, name) in resources {
                let index = match kind {
                    ResourceKind::Texture => &mut found.textures,
                    ResourceKind::Model => &mut found.models,
                    ResourceKind::Animation => &mut found.animations,
                };
                index.add(&key, BinderRef { binder: binder.clone(), name });
            }
            for effect in effects {
                let versions = found.effects.entry(effect.id).or_default();
                // The newer games have the same effect under an id everywhere. In the older ones its content tells
                let known = versions.iter_mut().find(|known| !format.is_ffx() || known.content == effect.content);
                let place = BinderRef { binder: binder.clone(), name: effect.name.clone() };
                let version = match known {
                    Some(version) => {
                        version.binders.push(place);
                        version
                    }
                    None => {
                        versions.push(NewVersion::new(effect, place, format));
                        let Some(new) = versions.last_mut() else { continue };
                        new
                    }
                };
                if version.resource_list.is_none() && !format.is_ffx() {
                    version.resource_list = lists.get(&text::fold(&version.stem)).cloned();
                }
            }
        }
        found
    }
}

impl NewVersion {
    fn new(effect: FoundEffect, place: BinderRef, format: &GameFormat) -> Self {
        let stem = if format.is_ffx() { text::file_stem(&effect.name).to_owned() } else { fxr3_stem(effect.id) };
        Self {
            stem,
            binders: vec![place],
            content: effect.content,
            vanilla: effect.vanilla,
            vanilla_packed: effect.vanilla_packed,
            resource_list: None,
        }
    }
}

/// Puts everything in the empty bank.
fn place(project: &mut Project, found: Found, binders: &[FileEntry]) -> Result<()> {
    let aliases = aliases(project)?;
    let mut entries = Vec::new();
    for (effect_id, versions) in found.effects {
        entries.extend(open_versions(project, effect_id, versions, aliases.get(&effect_id))?);
    }
    let bank = project.parts.get_mut::<FxBank>()?;
    for entry in entries {
        bank.insert(entry);
    }
    (bank.textures, bank.models, bank.animations) = (found.textures, found.models, found.animations);
    bank.table_binders = found.table_binders;
    bank.expect_records();
    bank.binders = binders.to_vec();
    bank.is_indexed = true;
    bank.touch();
    bank.touch_resources();
    Ok(())
}

/// The names of the effects by their ids.
fn aliases(project: &Project) -> Result<HashMap<i32, String>> {
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let named = aliases.list(AliasType::Particles).iter();
    Ok(named.filter_map(|alias| Some((text::parse_int(&alias.id)?, alias.name.clone()))).collect())
}

/// Makes the entries of an effect with their documents.
fn open_versions(
    project: &mut Project,
    effect_id: i32,
    versions: Vec<NewVersion>,
    alias: Option<&String>,
) -> Result<Vec<FxEntry>> {
    let mut entries = Vec::with_capacity(versions.len());
    for version in versions {
        let binder = version.binders.first().map(|place| place.binder.name.as_str()).unwrap_or_default();
        // The name of the main version is that of the file, the others say where they are
        let id = match entries.is_empty() {
            true => open_doc(project, &version.stem)?,
            false => open_doc(project, &format!("{} ({binder})", version.stem))?,
        };
        let places = sorted(version.binders);
        entries.push(FxEntry {
            id,
            effect_id,
            stem: version.stem.into(),
            versions: [].into(),
            binders: places.clone(),
            on_disk: places,
            state: LoadState::Unread,
            packed: Some(version.content),
            revision: 0,
            vanilla: version.vanilla,
            vanilla_packed: version.vanilla_packed,
            resource_list: ResourceList { content: version.resource_list, ..ResourceList::default() },
            is_list_replaced: false,
            record: RecordState::default(),
            record_requests: 0,
            has_record: false,
            alias: alias.cloned().unwrap_or_default(),
        });
    }
    let ids: Arc<[_]> = entries.iter().map(|entry| entry.id).collect();
    entries.iter_mut().for_each(|entry| entry.versions = ids.clone());
    Ok(entries)
}

impl FxBank {
    /// Puts a version of an effect that the binders have in the bank.
    fn insert(&mut self, entry: FxEntry) {
        if entry.is_main() {
            self.effects.insert(entry.effect_id, entry.id);
        }
        self.entries.insert(entry.id, entry);
    }

    /// After new files were found: with tables, every effect may have a record. Not all do, but looking for one costs
    /// nothing.
    fn expect_records(&mut self) {
        if !self.table_binders.is_empty() {
            let mains: Vec<_> = self.effects.values().copied().collect();
            mains.into_iter().for_each(|main| self.set_has_record(main, true));
        }
    }
}

/// Adds a binder that came to the project after the index was made, without touching what is unsaved. An effect that the
/// bank has with the same content is in this binder too from now on. The answer is what was left out: the effects of which
/// the bank has another content, by their names, or the binder itself when there is no such file.
pub fn index_binder(cx: &TaskContext, binder: &FileEntry) -> Result<Vec<String>> {
    let source = cx.read(Source::of)?;
    let files = &source.model.files;
    if !files.fs().exists(&binder.path) {
        return Ok(vec![binder.path.to_string()]);
    }
    let is_in_game = files.vanilla().exists(&binder.path);
    let read = source.read(binder, &Gate::new(MEMORY));
    let mut found = Some(
        read.map_err(|error| failure((source.text)("FX_Data_Failed_Index_Binder", &[binder.path.as_str()]), error))?,
    );
    cx.edit(|project| {
        let bank = project.parts.get::<FxBank>()?;
        if !bank.is_indexed {
            return Err(AppError::not_loaded((source.text)("FX_Data_Not_Indexed", &[])));
        }
        let found = found.take().ok_or_else(|| AppError::internal("Effects were found twice"))?;
        add_binder(project, found, is_in_game)
    })
}

fn add_binder(project: &mut Project, found: InBinder, is_in_game: bool) -> Result<Vec<String>> {
    let aliases = aliases(project)?;
    let InBinder { binder, effects, resources, lists, has_table } = found;
    let mut left_out = Vec::new();
    for effect in effects {
        let place = BinderRef { binder: binder.clone(), name: effect.name.clone() };
        let bank = project.parts.get::<FxBank>()?;
        if bank.is_id_taken(effect.id) {
            match bank.version_with(project, effect.id, &effect.content)? {
                Some(doc) => project.parts.get_mut::<FxBank>()?.found_in(doc, place)?,
                None => left_out.push(format!("f{}", effect.id)),
            }
            continue;
        }
        let id = effect.id;
        let mut version = NewVersion::new(effect, place, &bank.format.clone());
        version.resource_list = lists.get(&text::fold(text::file_stem(&version.binders[0].name))).cloned();
        version.vanilla = if is_in_game { VanillaStatus::Unchanged } else { VanillaStatus::Added };
        version.vanilla_packed = None;
        for entry in open_versions(project, id, vec![version], aliases.get(&id))? {
            project.parts.get_mut::<FxBank>()?.insert(entry);
        }
    }
    let bank = project.parts.get_mut::<FxBank>()?;
    for (kind, key, name) in resources {
        bank.resources_mut(kind).add(&key, BinderRef { binder: binder.clone(), name });
    }
    if has_table && bank.table_binders.iter().all(|known| known.path != binder.path) {
        bank.table_binders.push(binder.clone());
        bank.expect_records();
    }
    if bank.binders.iter().all(|known| known.path != binder.path) {
        bank.binders.push(binder);
        bank.binders = read_order(&bank.binders, bank.format.is_ffx());
    }
    bank.touch();
    bank.touch_resources();
    Ok(left_out)
}

impl FxBank {
    /// The version of an effect that has this content now, unsaved edits included.
    fn version_with(&self, project: &Project, effect_id: i32, content: &Packed) -> Result<Option<DocId>> {
        let Some(main) = self.get(effect_id) else { return Ok(None) };
        for version in self.versions_of(main) {
            let is_edited = version.effect().is_some() && project.documents().is_unsaved(version.id);
            let is_same = match (&version.packed, is_edited) {
                (Some(packed), false) => packed == content,
                _ => content.is_same(&self.source(version.id)?.to_bytes()?)?,
            };
            if is_same {
                return Ok(Some(version.id));
            }
        }
        Ok(None)
    }

    /// An effect was found in one more binder.
    fn found_in(&mut self, doc: DocId, place: BinderRef) -> Result<()> {
        let entry = self.entry_mut(doc)?;
        if !entry.is_in_binder(place.path()) {
            entry.binders = sorted(entry.binders.iter().cloned().chain([place.clone()]).collect());
        }
        entry.on_disk = sorted(entry.on_disk.iter().cloned().chain([place]).collect());
        Ok(())
    }
}

/// Lets binders into memory only as long as there is room.
struct Gate {
    limit: usize,
    used: Mutex<usize>,
    freed: Condvar,
    /// One thread reads at a time, so that no more than one binder is in memory whose size isn't counted yet.
    reading: Mutex<()>,
}

/// The room for one binder.
struct Pass<'a> {
    gate: &'a Gate,
    size: usize,
}

impl Gate {
    fn new(limit: usize) -> Self {
        Self { limit, used: Mutex::new(0), freed: Condvar::new(), reading: Mutex::new(()) }
    }

    /// None if there is no such file. Nobody may ask for a second binder while having a pass.
    fn read(&self, files: &dyn FileSystem, path: &VfsPath) -> Result<Option<(Vec<u8>, Pass<'_>)>> {
        let _turn = self.reading.lock();
        self.freed.wait_while(&mut self.used.lock(), |used| *used > self.limit);
        let Some(data) = files.try_read(path)? else { return Ok(None) };
        let size = data.len() + unpacked_size(&data);
        let mut used = self.used.lock();
        self.freed.wait_while(&mut used, |used| *used > 0 && used.saturating_add(size) > self.limit);
        *used += size;
        Ok(Some((data.to_vec(), Pass { gate: self, size })))
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        *self.gate.used.lock() -= self.size;
        self.gate.freed.notify_all();
    }
}

/// The size that a DCX says it has without its compression, 0 for other files. A damaged one can say anything, so it counts
/// no more than the bytes that can come of it.
fn unpacked_size(data: &[u8]) -> usize {
    let size = data.get(0x1C..0x20).filter(|_| data.starts_with(b"DCX\0"));
    let size = size.map_or(0, |size| u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize);
    size.min(data.len().saturating_mul(1100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_shared_out() {
        let gate = Gate::new(10);
        let take = |size: usize| {
            let mut used = gate.used.lock();
            gate.freed.wait_while(&mut used, |used| *used > 0 && *used + size > gate.limit);
            *used += size;
            Pass { gate: &gate, size }
        };
        let highest = AtomicUsize::new(0);
        thread::scope(|scope| {
            for size in [3, 25, 7, 4, 10, 1, 12, 6] {
                let (take, highest, gate) = (&take, &highest, &gate);
                scope.spawn(move || {
                    let _pass = take(size);
                    let used = *gate.used.lock();
                    if used > gate.limit {
                        assert_eq!(used, size, "a large one is alone");
                    }
                    highest.fetch_max(used, Ordering::Relaxed);
                });
            }
        });
        assert_eq!((*gate.used.lock(), highest.into_inner()), (0, 25));
    }
}
