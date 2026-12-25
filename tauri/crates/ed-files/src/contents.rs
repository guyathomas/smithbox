//! What is in the file that a view shows: the entries of a binder, also of those inside of it, and the textures of its TPFs.

use sb_contract::{AppError, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{Source, VfsPath};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use crate::container::{
    compression_name, is_tpf, may_be_container, name_of, Binder, Container, Kind, Reader, KEY_SEPARATOR,
};
use crate::tree::FileTree;
use crate::views::{FileViews, Shown};

/// Binders inside of others are listed but not opened below this.
const DEEPEST: usize = 4;

#[derive(Debug, Clone, Default)]
pub struct Contents {
    /// Another number for each time something was read.
    pub round: u32,
    /// An entry comes before those in it.
    pub entries: Vec<Entry>,
    /// Of all TPFs, in the order of the entries.
    pub textures: Vec<TextureName>,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: u32,
    /// In lower case, as in C#.
    pub name: String,
    /// The names of the binders that it is in and its own, after the container.
    pub key: String,
    /// The number in the container, or first that of the binder it is in, and so on. Two entries can have the same name.
    pub place: Vec<usize>,
    /// The index of the entry that it is in.
    pub parent: Option<usize>,
    pub is_tpf: bool,
    pub has_entries: bool,
}

#[derive(Debug, Clone)]
pub struct TextureName {
    pub id: u32,
    pub name: String,
    /// The id of the TPF it is in. `None` in a loose TPF.
    pub entry: Option<u32>,
    pub index: usize,
}

impl Contents {
    pub fn entry(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn texture(&self, id: u32) -> Option<&TextureName> {
        self.textures.iter().find(|texture| texture.id == id)
    }

    /// The ids of the entries that an entry is in.
    pub fn above(&self, index: usize) -> Vec<u32> {
        let above = std::iter::successors(self.entries[index].parent, |at| self.entries[*at].parent);
        above.map(|at| self.entries[at].id).collect()
    }
}

/// What the page says about a file, in the language of the user.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FileDetails")]
pub struct Details {
    /// Where it is read from, its size, its format and how many entries it has, each if it is known.
    pub lines: Vec<String>,
    /// As stored, in bytes.
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// There is a copy that the file manager can show.
    pub is_on_disk: bool,
    /// Why there are no entries.
    pub error: Option<AppError>,
}

/// Reads the file that a view shows, unless it was.
pub fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let (reader, file) = cx.read(|project| {
        let shown = project.parts.get::<FileViews>()?.get(view)?;
        let file = shown.file.filter(|_| matches!(shown.shown, Shown::Unread));
        let file = file.and_then(|id| Some((id, project.parts.get::<FileTree>().ok()?.file(id)?.entry.path.clone())));
        Ok((Reader::new(project)?, file))
    })?;
    let Some((id, path)) = file else { return Ok(()) };
    let mut details = details(&reader, &path);
    let mut contents = Contents::default();
    match open(cx, &reader, &path, &mut contents) {
        Ok(None) => {}
        Ok(Some(container)) => {
            let count = match &container.kind {
                Kind::Binder(binder) => binder.entries().len(),
                Kind::Tpf(tpf) => tpf.textures.len(),
            };
            let words = &reader.words;
            let compression = match compression_name(container.compression).as_str() {
                "None" | "" => words.get("FILE_ItemViewer_Uncompressed").to_owned(),
                name => name.to_owned(),
            };
            details.lines.push(words.format("FILE_ItemViewer_Format", &[&container.format, &compression]));
            details.lines.push(words.format("FILE_ItemViewer_Entry_Count", &[&count]));
        }
        Err(error) => {
            cx.check()?;
            let error = reader.failed_with(path.as_str(), &error);
            tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
            details.error = Some(error);
        }
    }
    cx.edit(|project| {
        contents.round = project.new_id();
        for entry in &mut contents.entries {
            entry.id = project.new_id();
        }
        for texture in &mut contents.textures {
            texture.id = project.new_id();
            // Until now it was the index
            texture.entry = texture.entry.map(|index| contents.entries[index as usize].id);
        }
        // Unless another one was selected meanwhile
        if project.parts.get::<FileViews>()?.get(view)?.file == Some(id) {
            FileViews::update(project, view, |view| view.read(details, contents))?;
        }
        Ok(())
    })
}

fn details(reader: &Reader, path: &VfsPath) -> Details {
    let words = &reader.words;
    let mut details = Details::default();
    let Some(stored) = reader.files.fs().stored(path) else { return details };
    let place = match &stored.source {
        Source::Project(_) => words.get("FILE_ItemViewer_Stored_Project").to_owned(),
        Source::GameFolder(_) => words.get("FILE_ItemViewer_Stored_Loose").to_owned(),
        Source::Archive(header) => {
            let data = header.with_extension("bdt");
            let name = data.file_name().unwrap_or_default().to_string_lossy();
            words.format("FILE_ItemViewer_Stored_Archive", &[&name.as_ref()])
        }
    };
    details.is_on_disk = !matches!(stored.source, Source::Archive(_));
    details.lines.push(words.format("FILE_ItemViewer_Stored_In", &[&place]));
    let sizes: [&str; 2] = [&size_text(stored.size), &with_commas(stored.size)];
    details.lines.push(words.format("FILE_ItemViewer_Size", &[&sizes[0], &sizes[1]]));
    details.size = Some(stored.size);
    details
}

/// `1.5 MB`
fn size_text(bytes: u64) -> String {
    let units = ["KB", "MB", "GB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    let text = format!("{value:.2}");
    format!("{} {}", text.trim_end_matches('0').trim_end_matches('.'), units[unit])
}

/// `1,536`
fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn open(cx: &TaskContext, reader: &Reader, path: &VfsPath, contents: &mut Contents) -> Result<Option<Container>> {
    if !may_be_container(path.as_str()) {
        return Ok(None);
    }
    cx.message(cx.shared().get::<Localization>().get("FILE_ItemViewer_Loading"));
    let Some(container) = reader.open(path)? else { return Ok(None) };
    match &container.kind {
        Kind::Tpf(tpf) => {
            add_textures(contents, None, tpf);
        }
        Kind::Binder(binder) => {
            Listing { cx, reader, path, contents, top: binder.entries().len() }.add(binder, None, 1)?;
        }
    }
    Ok(Some(container))
}

fn add_textures(contents: &mut Contents, entry: Option<usize>, tpf: &sb_assets::Tpf) {
    let names = tpf.textures.iter().enumerate().map(|(index, texture)| TextureName {
        id: 0,
        name: texture.name.clone(),
        entry: entry.map(|index| index as u32),
        index,
    });
    contents.textures.extend(names);
}

struct Listing<'a> {
    cx: &'a TaskContext,
    reader: &'a Reader,
    path: &'a VfsPath,
    contents: &'a mut Contents,
    /// How many entries the container has, for the progress.
    top: usize,
}

impl Listing<'_> {
    fn add(&mut self, binder: &Binder, parent: Option<usize>, depth: usize) -> Result<()> {
        for (number, header) in binder.entries().iter().enumerate() {
            match parent {
                None => self.cx.progress(number, self.top)?,
                Some(_) => self.cx.check()?,
            }
            let name = to_lower_invariant(name_of(header));
            let (mut key, mut place) = match parent.map(|parent| &self.contents.entries[parent]) {
                Some(parent) => (format!("{}{KEY_SEPARATOR}", parent.key), parent.place.clone()),
                None => (String::new(), Vec::new()),
            };
            key.push_str(&name);
            place.push(number);
            let index = self.contents.entries.len();
            let is_tpf = is_tpf(&name);
            let may_have_entries = !is_tpf && depth < DEEPEST && may_be_container(&name);
            self.contents.entries.push(Entry { id: 0, name, key, place, parent, is_tpf, has_entries: false });
            if !is_tpf && !may_have_entries {
                continue;
            }
            // A bad entry only loses what is in it
            if let Err(error) = self.open(binder, header, index, depth) {
                self.cx.check()?;
                let place = format!("{} > {}", self.path.as_str(), self.contents.entries[index].key);
                let error = self.reader.failed_with(&place, &error);
                tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
            }
        }
        Ok(())
    }

    fn open(
        &mut self,
        binder: &Binder,
        header: &sb_containers::BinderFileHeader,
        index: usize,
        depth: usize,
    ) -> Result<()> {
        if self.contents.entries[index].is_tpf {
            let data = binder.data(header)?;
            // Some binders have empty ones
            if !data.is_empty() {
                let (tpf, _) = sb_containers::read_file_with::<sb_assets::Tpf>(&data, &self.reader.options)?;
                add_textures(self.contents, Some(index), &tpf);
            }
            return Ok(());
        }
        if let Some(Container { kind: Kind::Binder(inner), .. }) = self.reader.open_entry(binder, header)? {
            self.contents.entries[index].has_entries = !inner.entries().is_empty();
            self.add(&inner, Some(index), depth + 1)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        for (bytes, text) in
            [(0, "0 B"), (1023, "1023 B"), (1024, "1 KB"), (1536, "1.5 KB"), (5 << 20, "5 MB"), (3 << 40, "3072 GB")]
        {
            assert_eq!(size_text(bytes), text);
        }
        for (number, text) in [(0, "0"), (999, "999"), (1000, "1,000"), (1234567, "1,234,567")] {
            assert_eq!(with_commas(number), text);
        }
    }
}
