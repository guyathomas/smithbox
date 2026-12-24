//! Reads containers and hands on what is wanted of them: `ContainerLoadAction.cs`

use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

use sb_assets::tpf::{Texture, Tpf};
use sb_containers::binder::BinderFileHeader;
use sb_containers::{read_file_with, unwrap_dcx};
use sb_core::app_host::crash::guarded;
use sb_io::encoding::to_lower_invariant;
use sb_project::locators::resource_name::file_name;

use super::budget::Share;
use super::classify::{format_of, kind_of, Format};
use super::container::{Binder, Bytes, Files};
use super::job::{Job, Ticket};
use super::loaders::{Compendium, Source};
use super::manager::Shared;
use super::{ContainerError, Kind};

/// Binders are inside binders at most this often, so that no made-up file keeps a thread for ever
pub(super) const MAX_NESTING: usize = 4;

/// A container to read
pub(super) struct ToRead {
    pub ticket: Ticket,
    /// Of a container from memory
    pub bytes: Option<Vec<u8>>,
}

/// Something in it that is to be made into a resource
pub(super) struct ToParse {
    pub ticket: Ticket,
    pub kind: Kind,
    pub source: Source,
    pub data: Data,
    pub compendium: Option<Arc<Compendium>>,
    pub share: Share,
}

pub(super) enum Data {
    File(Vec<u8>),
    Texture(Texture),
}

struct Reading<'a> {
    shared: &'a Shared,
    ticket: &'a Ticket,
    files: Files<'a>,
    /// Counts all entries, also those that aren't loaded, so that each has the same place in every load
    entries: u32,
}

/// Why no more is read of a container
enum Stop {
    GivenUp,
    Failed(ContainerError),
}

impl<E: Into<ContainerError>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

pub(super) fn read(shared: &Shared, ToRead { ticket, bytes }: ToRead) {
    let job = &*ticket.job;
    if job.is_given_up() {
        return;
    }
    shared.tracker.set_current_file(file_name(&job.container.path()));
    let options = shared.settings.lock().read;
    let files = Files { project: &shared.project, container: &job.container, options };
    let mut reading = Reading { shared, ticket: &ticket, files, entries: 0 };
    let (pool, container) = (&job.pool.name, &job.container);
    match guarded(|| reading.read_container(bytes)) {
        Some(Ok(())) => job.was_read.store(true, SeqCst),
        Some(Err(Stop::GivenUp)) => tracing::debug!("{pool}: {container} is wanted no more"),
        Some(Err(Stop::Failed(error @ (ContainerError::Missing | ContainerError::Unsupported)))) => {
            tracing::info!("{pool}: {container} was not loaded: {error}")
        }
        Some(Err(Stop::Failed(error))) => tracing::error!("{pool}: {container} can't be read: {error}"),
        None => tracing::error!("{pool}: reading {container} failed"),
    }
}

impl<'a> Reading<'a> {
    fn job(&self) -> &'a Job {
        &self.ticket.job
    }

    fn read_container(&mut self, bytes: Option<Vec<u8>>) -> Result<(), Stop> {
        let format = self.files.format();
        if format == Format::File {
            return self.loose_file(bytes);
        }
        // Nothing more is read while there is no room
        let share = self.shared.budget.take(0).ok_or(Stop::GivenUp)?;
        let bytes = self.bytes(bytes)?;
        match format {
            Format::Tpf => self.tpf(&bytes, share),
            Format::SplitBinder => {
                let binder = self.files.open_split(&bytes)?;
                self.binder(&binder, 0)
            }
            Format::Binder | Format::File => {
                let binder = self.files.open_binder(bytes)?;
                self.binder(&binder, 0)
            }
        }
    }

    fn bytes(&self, given: Option<Vec<u8>>) -> Result<Bytes, ContainerError> {
        given.map_or_else(|| self.files.read(), |bytes| Ok(Bytes::Own(bytes)))
    }

    /// The place of the next entry in the order of all that is loaded into the pool
    fn next_order(&mut self) -> u64 {
        self.entries += 1;
        u64::from(self.job().sequence) << 32 | u64::from(self.entries - 1)
    }

    /// A resource in a file of its own. The C# lets each kind read that by itself, which comes to the same.
    fn loose_file(&mut self, bytes: Option<Vec<u8>>) -> Result<(), Stop> {
        let path = self.job().container.path();
        let kind = kind_of(&path, &path, true, self.job().options.kinds).ok_or(ContainerError::Unsupported)?;
        let source = Source::new(&path, &self.job().container, self.next_order());
        if !self.wants(kind, &source) {
            return Ok(());
        }
        let mut share = self.shared.budget.take(0).ok_or(Stop::GivenUp)?;
        let data = self.bytes(bytes)?.unwrapped(&self.files.options)?;
        share.resize(data.len() as u64);
        self.hand_on(kind, source, Data::File(data), None, share);
        Ok(())
    }

    fn binder(&mut self, binder: &Binder, depth: usize) -> Result<(), Stop> {
        let mut compendium = None;
        for file in binder.files() {
            let order = self.next_order();
            let entry = file.name.as_deref().unwrap_or_default();
            if file_name(entry).is_empty() {
                continue;
            }
            if self.job().is_given_up() {
                return Err(Stop::GivenUp);
            }
            let container = &self.ticket.job.container;
            match guarded(|| self.entry(binder, file, entry, order, depth, &mut compendium)) {
                Some(Ok(())) => {}
                Some(Err(Stop::GivenUp)) => return Err(Stop::GivenUp),
                // The others may be good
                Some(Err(Stop::Failed(error))) => tracing::error!("{entry} in {container} can't be read: {error}"),
                None => tracing::error!("reading {entry} in {container} failed"),
            }
        }
        Ok(())
    }

    fn entry(
        &mut self,
        binder: &Binder,
        file: &BinderFileHeader,
        entry: &str,
        order: u64,
        depth: usize,
        compendium: &mut Option<Option<Arc<Compendium>>>,
    ) -> Result<(), Stop> {
        let wants_textures = self.job().options.kinds.contains(Kind::Texture);
        match format_of(entry) {
            Format::Tpf if wants_textures => {
                let share = self.take_share(file)?;
                self.tpf(&binder.read(file)?, share)
            }
            Format::Binder if depth < MAX_NESTING => {
                let nested = self.files.open_binder(Bytes::Own(binder.read(file)?))?;
                self.binder(&nested, depth + 1)
            }
            // The only split binders in others have textures, so without them the data needn't be read
            Format::SplitBinder if depth < MAX_NESTING && wants_textures => {
                match self.files.open_nested_split(&binder.read(file)?, file_name(entry))? {
                    Some(nested) => self.binder(&nested, depth + 1),
                    None => Ok(()),
                }
            }
            Format::Tpf | Format::Binder | Format::SplitBinder => Ok(()),
            Format::File => {
                let job = &self.ticket.job;
                let container = &job.container;
                let Some(kind) = kind_of(entry, &container.path(), false, job.options.kinds) else { return Ok(()) };
                let source = Source::new(entry, container, order);
                if !self.wants(kind, &source) {
                    return Ok(());
                }
                let mut share = self.take_share(file)?;
                let data = Bytes::Own(binder.read(file)?).unwrapped(&self.files.options)?;
                share.resize(data.len() as u64);
                let compendium = match kind {
                    Kind::Collision => compendium.get_or_insert_with(|| self.compendium(binder)).clone(),
                    _ => None,
                };
                self.hand_on(kind, source, Data::File(data), compendium, share);
                Ok(())
            }
        }
    }

    /// Waits until there is room for a file in a binder. Nothing else is held then that another reader waits for.
    fn take_share(&self, file: &BinderFileHeader) -> Result<Share, Stop> {
        let size = file.uncompressed_size.max(file.compressed_size).max(0);
        self.shared.budget.take(size as u64).ok_or(Stop::GivenUp)
    }

    fn tpf(&mut self, bytes: &[u8], mut share: Share) -> Result<(), Stop> {
        if !self.job().options.kinds.contains(Kind::Texture) {
            return Ok(());
        }
        let (tpf, _) = read_file_with::<Tpf>(bytes, &self.files.options)?;
        let mut wanted = Vec::new();
        for texture in tpf.textures {
            let source = Source::new(&texture.name, &self.job().container, self.next_order());
            if self.wants(Kind::Texture, &source) {
                wanted.push((source, texture));
            }
        }
        share.resize(wanted.iter().map(|(_, texture)| texture.bytes.len() as u64).sum());
        for (source, texture) in wanted {
            let share = share.split(texture.bytes.len() as u64);
            self.hand_on(Kind::Texture, source, Data::Texture(texture), None, share);
        }
        Ok(())
    }

    fn compendium(&self, binder: &Binder) -> Option<Arc<Compendium>> {
        let has_name = |file: &&BinderFileHeader| {
            file.name.as_ref().is_some_and(|name| to_lower_invariant(name).contains(".compendium"))
        };
        let file = binder.files().iter().find(has_name)?;
        let bytes = binder.read(file).and_then(|bytes| Ok(unwrap_dcx(&bytes, &self.files.options)?.0.into_owned()));
        match bytes {
            Ok(bytes) => Some(Arc::new(Compendium::new(bytes))),
            Err(error) => {
                tracing::error!("the compendium in {} can't be read: {error}", self.job().container);
                None
            }
        }
    }

    fn wants(&self, kind: Kind, source: &Source) -> bool {
        let job = self.job();
        job.options.wants(&source.name)
            && (kind == Kind::Texture || self.shared.loaders.get(kind).is_some())
            && job.pool.state.lock().should_load(kind, source, job.number, &job.options)
    }

    fn hand_on(&self, kind: Kind, source: Source, data: Data, compendium: Option<Arc<Compendium>>, share: Share) {
        let ticket = self.ticket.for_resource();
        self.shared.to_parse.push(ToParse { ticket, kind, source, data, compendium, share });
    }
}
