//! The files of the project and the game, how the project is set up, and its aliases (`McpFileTools.cs`).

use sb_containers::{is_dcx, DcxType, Game, ReadOptions};
use sb_contract::{AppError, Descriptor, VanillaStatus};
use sb_core::app_host;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_project::vfs::{FileSystem, Listed, Source, VfsPath};
use sb_settings::Settings;
use serde_json::{json, Map, Value};

use super::super::tool::{Kind, Tool, ToolCall, ToolError, ToolResult};
use super::container::{unpacked, Container};
use super::data::Data;

/// Of a file, in one answer.
const MAX_READ: usize = 65536;

pub(super) fn tools() -> Vec<Tool> {
    let entry = "Optional: a file inside the container, nested with |.";
    let list_files = Tool::reads(
        "list_files",
        "List a folder of the game and project files",
        "Lists a folder of the files the editors see: the project folder laid over the game's archives and loose files. \
        Each file says where it comes from (project, archive or loose). Paths are like /chr or /map/m10_00_00_00.",
    )
    .option("folder", Kind::Text, "/", "Folder path. Default / (the root).")
    .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
    .option("offset", Kind::Integer, 0, "Skip this many files. Default 0.")
    .option("limit", Kind::Integer, 300, "At most this many files. Default 300.")
    .runs(list_files);

    let find_files = Tool::reads(
        "find_files",
        "Find files by name",
        "Finds files by name in the project's file dictionary (every game file Smithbox knows, plus the project's own \
        new files): by part of the name and/or extension.",
    )
    .option("name", Kind::Text, Value::Null, "Optional: part of the file name, e.g. c3000 or m10_00.")
    .option("extension", Kind::Text, Value::Null, "Optional: the extension, e.g. chrbnd, msb, fmg (without dcx).")
    .option("folder", Kind::Text, Value::Null, "Optional: only files under this folder, e.g. /chr.")
    .option("limit", Kind::Integer, 200, "At most this many. Default 200.")
    .runs(find_files);

    let get_file_info = Tool::reads(
        "get_file_info",
        "Read a file's details",
        "A file's details: where it comes from (project, which game archive, or loose), size, DCX compression, the \
        format from its magic, whether the project's copy differs from the game's, and for a container (BND, BXF, TPF) \
        the files inside. A file inside a container is given as entry, nested with | (e.g. \
        c0000.chrtpfbhd|c0000_a.tpf).",
    )
    .input("path", Kind::Text, "File path, e.g. /chr/c3000.chrbnd.dcx.")
    .option("entry", Kind::Text, Value::Null, entry)
    .option("limit", Kind::Integer, 300, "At most this many container entries. Default 300.")
    .runs(get_file_info);

    let read_file = Tool::reads(
        "read_file",
        "Read a file's bytes or text",
        "Reads part of a file (or of a file inside a container), DCX-decompressed: as text (UTF-8, or UTF-16 with a \
        BOM) for text files such as .lua, .xml, .txt, .json, or as hex. At most 64 KB per call; page with offset.",
    )
    .input("path", Kind::Text, "File path, e.g. /script/aicommon.luabnd.dcx.")
    .option("entry", Kind::Text, Value::Null, entry)
    .option("mode", Kind::Text, Value::Null, "'text' (default for known text extensions) or 'hex'.")
    .option("offset", Kind::Integer, 0, "Byte offset. Default 0.")
    .option("length", Kind::Integer, Value::Null, "Bytes to read, at most 65536. Default 4096 for hex, 65536 for text.")
    .runs(read_file);

    let get_project_info = Tool::reads(
        "get_project_info",
        "Read the project's setup",
        "The project's setup: name, game, project and game folders, which editors it enables, the project settings that \
        change how files are found and saved, and how many aliases of each type it has. get_status has the editors' \
        load state and unsaved files.",
    )
    .runs(get_project_info);

    let list_aliases = Tool::reads(
        "list_aliases",
        "List the project's aliases",
        "Lists one type of alias (the display names Smithbox gives IDs): Characters, Assets, MapPieces, MapNames, \
        Parts, Cutscenes, EventFlags, Gparams, Movies, Particles, Sounds, TalkScripts, TimeActs, Animations, Events, \
        EsdFiles, EsdMachines.",
    )
    .input("type", Kind::Text, "Alias type, e.g. Characters.")
    .option("filter", Kind::Text, Value::Null, "Optional: only IDs, names or tags containing this text.")
    .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
    .runs(list_aliases);
    vec![list_files, find_files, get_file_info, read_file, get_project_info, list_aliases]
}

/// A copy, so that files are read without holding the project.
fn model(call: &ToolCall) -> ToolResult<ProjectModel> {
    call.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))
}

fn contains(text: &str, lower: &str) -> bool {
    text.to_lowercase().contains(lower)
}

/// In lower case. Empty when everything is wanted.
fn wanted(call: &ToolCall, name: &str) -> String {
    call.trimmed(name).unwrap_or_default().to_lowercase()
}

/// How an answer names a folder, whether it is there or not.
fn folder_text(folder: &str) -> String {
    let folder = folder.trim().replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    if folder.starts_with('/') {
        folder.to_owned()
    } else {
        format!("/{folder}")
    }
}

fn list_files(call: &ToolCall) -> ToolResult<Value> {
    let model = model(call)?;
    let folder = folder_text(call.given("folder").unwrap_or("/"));
    let missing = || ToolError::new(format!("No folder '{folder}'."));
    let path = VfsPath::new(&folder).map_err(|_| missing())?;
    let listed = model.files.fs().list(&path)?;
    if listed.is_empty() && !is_folder(model.files.fs(), &path)? {
        return Err(missing());
    }
    let filter = wanted(call, "filter");
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for Listed { name, is_folder } in listed {
        if contains(&name, &filter) {
            if is_folder { &mut folders } else { &mut files }.push(name);
        }
    }
    // As .NET does it without regard to case, where `_` comes after the letters
    folders.sort_by_cached_key(|name| name.to_uppercase());
    files.sort_by_cached_key(|name| name.to_uppercase());
    folders.truncate(1000);
    let offset = call.integer("offset");
    let shown = files.iter().skip(usize::try_from(offset).unwrap_or_default()).take(call.limit("limit", 1000));
    let shown = shown.map(|name| {
        let source = path.join(name).ok().and_then(|file| source_text(&model, &file));
        json!({ "name": name, "source": source })
    });
    Ok(json!({
        "folder": folder,
        "folders": folders,
        "fileCount": files.len(),
        "offset": offset,
        "files": shown.collect::<Vec<_>>()
    }))
}

/// Of a folder without anything in it.
fn is_folder(files: &dyn FileSystem, path: &VfsPath) -> ToolResult<bool> {
    if path.file_name().is_empty() {
        return Ok(true);
    }
    let name = path.file_name().to_lowercase();
    let siblings = files.list(&path.parent())?;
    Ok(siblings.iter().any(|entry| entry.is_folder && entry.name.to_lowercase() == name))
}

fn source_text(model: &ProjectModel, path: &VfsPath) -> Option<String> {
    Some(match model.files.fs().source(path)? {
        Source::Project(_) => "project".to_owned(),
        Source::GameFolder(_) => "loose".to_owned(),
        Source::Archive(header) => {
            let data = header.with_extension("bdt");
            format!("archive {}", data.file_name().unwrap_or_default().to_string_lossy())
        }
    })
}

fn find_files(call: &ToolCall) -> ToolResult<Value> {
    let (name, extension) = (wanted(call, "name"), wanted(call, "extension"));
    let folder = call.trimmed("folder").map(|folder| folder_text(folder).to_lowercase());
    if name.is_empty() && extension.is_empty() && folder.is_none() {
        return Err(ToolError::new("Give a name, an extension or a folder."));
    }
    let model = model(call)?;
    let extension = extension.trim_start_matches('.');
    let mut found: Vec<_> = model
        .locator
        .files()
        .iter()
        .filter(|file| contains(&file.name, &name) || contains(file.path.as_str(), &name))
        .filter(|file| extension.is_empty() || *file.extension == *extension)
        .filter(|file| folder.as_ref().is_none_or(|folder| file.folder().to_lowercase().starts_with(folder)))
        .collect();
    found.sort_by_cached_key(|file| file.path.as_str().to_uppercase());
    let shown = found.iter().take(call.limit("limit", 2000)).map(
        |file| json!({ "path": file.path, "archive": Some(&*file.archive).filter(|archive| !archive.is_empty()) }),
    );
    Ok(json!({ "count": found.len(), "files": shown.collect::<Vec<_>>() }))
}

/// A file that a tool was asked for, or one in it.
struct Opened {
    model: ProjectModel,
    path: VfsPath,
    /// How the answer names it.
    path_text: String,
    entry: Option<String>,
    /// As it is stored.
    size: u64,
    compression: DcxType,
    data: Data,
    options: ReadOptions,
}

impl Opened {
    fn new(call: &ToolCall) -> ToolResult<Self> {
        let model = model(call)?;
        let Some(path_text) = call.trimmed("path").map(|path| path.replace('\\', "/")) else {
            return Err(ToolError::new("A file path is required, e.g. /chr/c3000.chrbnd.dcx."));
        };
        let path_text = if path_text.starts_with('/') { path_text } else { format!("/{path_text}") };
        let missing = || ToolError::new(format!("No file '{path_text}'. Use list_files or find_files."));
        let path = VfsPath::new(&path_text).map_err(|_| missing())?;
        let data = Data::find(model.files.fs(), &path)?.ok_or_else(missing)?;
        let options = read_options(call, &model);
        let (size, compression) = (data.size(), DcxType::None);
        let mut opened = Self { model, path, path_text, entry: None, size, compression, data, options };
        opened.unpack()?;
        if let Some(entry) = call.trimmed("entry") {
            let path = opened.path_text.clone();
            let not_container = || ToolError::new(format!("{path} is not a container."));
            let container = opened.container()?.ok_or_else(not_container)?;
            let data = container.read(entry, &opened.options)?.ok_or_else(|| {
                let given = call.text("entry");
                ToolError::new(format!("{path} has no entry '{given}' (nest with |)."))
            })?;
            opened.data = Data::Read(data.into());
            opened.entry = Some(entry.to_owned());
            opened.unpack()?;
        }
        Ok(opened)
    }

    fn unpack(&mut self) -> ToolResult<()> {
        (self.size, self.compression) = (self.data.size(), DcxType::None);
        if is_dcx(&self.data.part(0, 4)?) {
            let (data, compression) = unpacked(std::mem::take(&mut self.data).whole()?, &self.options)?;
            (self.data, self.compression) = (Data::Read(data), compression);
        }
        Ok(())
    }

    fn name(&self) -> &str {
        let entry = self.entry.as_ref().and_then(|entry| entry.rsplit('|').next());
        entry.unwrap_or(&self.path_text)
    }

    /// `None` when it isn't one. Takes the data, which would otherwise be there twice.
    fn container(&mut self) -> ToolResult<Option<Container>> {
        if !Container::is_one(&self.data.part(0, 4)?) {
            return Ok(None);
        }
        let data = std::mem::take(&mut self.data).whole()?;
        let files = self.model.files.fs();
        let sibling = |path: &str| Data::find(files, &VfsPath::new(path)?)?.map(|data| data.whole()).transpose();
        Container::open(data, self.name(), &sibling, &self.options)
    }
}

/// As the settings say to read the game's files.
fn read_options(call: &ToolCall, model: &ProjectModel) -> ReadOptions {
    let program = &call.host().shared.get::<Settings>().program;
    // Both write their names the same
    let game = serde_json::from_value::<Game>(model.descriptor.project_type.to_string().into()).ok();
    let dcx_fallback = game.filter(|_| program.System_Apply_DCX_Heuristic).and_then(DcxType::fallback_for);
    ReadOptions { ignore_asserts: program.System_Ignore_Read_Asserts, dcx_fallback }
}

fn get_file_info(call: &ToolCall) -> ToolResult<Value> {
    let mut file = Opened::new(call)?;
    let (uncompressed_size, magic) = (file.data.size(), magic(&file.data.part(0, 4)?));
    let source = file.entry.is_none().then(|| source_text(&file.model, &file.path)).flatten();
    // To compare the project's copy, both would be read as a whole
    let is_comparable = source.as_deref() != Some("project") || !file.data.is_too_large();
    let is_compressed = file.compression != DcxType::None;
    let (container, error) = match file.container() {
        Ok(container) => (container, None),
        Err(ToolError::Told(message) | ToolError::Failed(AppError { message, .. })) => (None, Some(message)),
    };
    let container = container.map(|container| {
        let shown: Vec<_> = container.names.iter().take(call.limit("limit", 2000)).collect();
        json!({
            "kind": container.kind, "format": container.format, "count": container.names.len(), "files": shown
        })
    });
    let status = || match file.model.files.status(&file.path) {
        VanillaStatus::None => "unknown (being compared; ask again)".to_owned(),
        status => format!("{status:?}"),
    };
    let status = || if is_comparable { status() } else { "unknown (larger than 2 GB)".to_owned() };
    Ok(json!({
        "path": file.path_text,
        "entry": file.entry,
        "source": source,
        "status": file.entry.is_none().then(status),
        "size": file.size,
        "compression": is_compressed.then_some(file.compression),
        "uncompressedSize": is_compressed.then_some(uncompressed_size),
        "magic": magic,
        "container": container,
        "containerError": error
    }))
}

/// The first four bytes, if they are a text.
fn magic(data: &[u8]) -> Option<String> {
    let magic = data.get(..4).filter(|magic| magic.iter().all(|byte| (0x20..=0x7E).contains(byte)))?;
    String::from_utf8(magic.to_vec()).ok()
}

const TEXT_EXTENSIONS: [&str; 11] = ["lua", "xml", "txt", "json", "csv", "ini", "hks", "py", "md", "fx", "hlsl"];

fn read_file(call: &ToolCall) -> ToolResult<Value> {
    let file = Opened::new(call)?;
    let name = file.name().to_lowercase();
    let name = name.strip_suffix(".dcx").unwrap_or(&name);
    let is_text = match call.text("mode").trim().to_lowercase().as_str() {
        "text" => true,
        "hex" => false,
        "" => name.rsplit_once('.').is_some_and(|(_, extension)| TEXT_EXTENSIONS.contains(&extension)),
        _ => return Err(ToolError::new("mode must be 'text' or 'hex'.")),
    };
    let size = file.data.size();
    let start = u64::try_from(call.integer("offset")).unwrap_or_default().min(size);
    let count = match call.given_integer("length") {
        Some(length) => usize::try_from(length).unwrap_or_default(),
        None if is_text => MAX_READ,
        None => 4096,
    };
    let part = file.data.part(start, count.min(MAX_READ))?;
    let end = start + part.len() as u64;
    Ok(json!({
        "path": file.path_text,
        "entry": file.entry,
        "size": size,
        "offset": start,
        "length": part.len(),
        "more": (end < size).then_some(true),
        "mode": if is_text { "text" } else { "hex" },
        "content": if is_text { text_of(&part, start == 0) } else { hex_of(&part, start) }
    }))
}

/// Without the mark at the start of the file that says how the text is encoded.
fn text_of(data: &[u8], is_start: bool) -> String {
    if let Some(utf16) = data.strip_prefix(b"\xFF\xFE").filter(|_| is_start) {
        let mut text: String = char::decode_utf16(utf16.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)))
            .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        if utf16.len() % 2 == 1 {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        return text;
    }
    let data = data.strip_prefix(b"\xEF\xBB\xBF").filter(|_| is_start).unwrap_or(data);
    String::from_utf8_lossy(data).into_owned()
}

fn hex_of(data: &[u8], start: u64) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(data.len() * 4);
    for (index, bytes) in data.chunks(16).enumerate() {
        // Writing to a string can't fail
        let _ = write!(text, "{}{:08X}: ", if index == 0 { "" } else { "\n" }, start + index as u64 * 16);
        for byte in bytes {
            let _ = write!(text, "{byte:02X} ");
        }
    }
    text
}

fn get_project_info(call: &ToolCall) -> ToolResult<Value> {
    let (model, descriptor) =
        call.read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), app_host::descriptor(project)?)))?;
    let aliases: Map<_, _> = model
        .aliases
        .types()
        .map(|kind| (kind.name().to_owned(), model.aliases.list(kind).len().into()))
        .filter(|(_, count)| *count != 0)
        .collect();
    let settings = &call.host().shared.get::<Settings>().project;
    Ok(json!({
        "name": descriptor.project_name,
        "game": descriptor.project_type.to_string(),
        "projectFolder": descriptor.project_path,
        "gameFolder": descriptor.data_path,
        "profile": Some(model.profile.file_dictionary).filter(|name| !name.is_empty()),
        "enabledEditors": enabled_editors(&descriptor)?,
        "settings": {
            "scanProjectForNewFiles": settings.Project_Scan_Directory_For_Additions,
            "preferLooseFiles": settings.Project_VFS_Prefer_Loose_Files,
            "backupSaves": settings.Project_Enable_Backup_Saves,
            "automaticSave": settings.Project_Enable_Automatic_Save
        },
        "aliases": aliases,
        "files": model.locator.files().len()
    }))
}

/// From the keys of the project's file: `EnableMapEditor` is `MapEditor`.
fn enabled_editors(descriptor: &Descriptor) -> ToolResult<Map<String, Value>> {
    let known = Descriptor { unknown: Map::new(), ..descriptor.clone() };
    let mut enabled: Vec<_> = serde_json::from_value::<Map<_, _>>(serde_json::to_value(known)?)?
        .into_iter()
        .filter(|(key, _)| key != "EnableExternalMaterialData")
        .filter_map(|(key, value)| Some((key.strip_prefix("Enable")?.to_owned(), value)))
        .collect();
    enabled.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(enabled.into_iter().collect())
}

fn list_aliases(call: &ToolCall) -> ToolResult<Value> {
    let model = model(call)?;
    let given = call.text("type");
    let kind = AliasType::ALL.iter().find(|kind| kind.name().eq_ignore_ascii_case(given.trim()));
    let kind = *kind.ok_or_else(|| {
        let names: Vec<_> = AliasType::ALL.iter().map(|kind| kind.name()).collect();
        ToolError::new(format!("Unknown alias type '{given}'. Use one of: {}.", names.join(", ")))
    })?;
    let filter = wanted(call, "filter");
    let found = model.aliases.list(kind).iter().filter(|alias| {
        contains(&alias.id, &filter)
            || contains(&alias.name, &filter)
            || alias.tags.iter().any(|tag| contains(tag, &filter))
    });
    let found: Vec<_> = found.collect();
    let shown = found.iter().take(call.limit("limit", 5000)).map(|alias| {
        json!({
            "id": alias.id,
            "name": alias.name,
            "description": Some(&alias.description).filter(|text| !text.is_empty()),
            "tags": Some(&alias.tags).filter(|tags| !tags.is_empty())
        })
    });
    Ok(json!({ "type": kind.name(), "count": found.len(), "aliases": shown.collect::<Vec<_>>() }))
}
