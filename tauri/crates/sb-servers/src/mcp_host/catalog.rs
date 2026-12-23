//! All tools and reference texts, and which tools are offered now (`McpToolGroups.cs`). Fewer tools mean less for the
//! model to read on each request, and fewer wrong choices.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{Project, Shared};
use sb_settings::Settings;

use super::capture_mode::{CaptureMode, Shutdown};
use super::editors;
use super::tool::{Tool, ToolCall, ToolResult};

/// The groups of tools a user can switch, in the order of the settings, with the localization key of each name.
pub const GROUPS: [(&str, &str); 21] = [
    ("params", "PREF_Mcp_Group_Params"),
    ("text", "PREF_Mcp_Group_Text"),
    ("maps", "PREF_Mcp_Group_Maps"),
    ("gparams", "PREF_Mcp_Group_Gparams"),
    ("timeacts", "PREF_Mcp_Group_TimeActs"),
    ("emevd", "PREF_Mcp_Group_Emevd"),
    ("esd", "PREF_Mcp_Group_Esd"),
    ("lua", "PREF_Mcp_Group_Lua"),
    ("materials", "PREF_Mcp_Group_Materials"),
    ("behaviors", "PREF_Mcp_Group_Behaviors"),
    ("textures", "PREF_Mcp_Group_Textures"),
    ("models", "PREF_Mcp_Group_Models"),
    ("views", "PREF_Mcp_Group_Views"),
    ("cutscenes", "PREF_Mcp_Group_Cutscenes"),
    ("fx", "PREF_Mcp_Group_Fx"),
    ("projectiles", "PREF_Mcp_Group_Projectiles"),
    ("havok", "PREF_Mcp_Group_Havok"),
    ("sounds", "PREF_Mcp_Group_Sounds"),
    ("animations", "PREF_Mcp_Group_Animations"),
    ("faces", "PREF_Mcp_Group_Faces"),
    ("bhv", "PREF_Mcp_Group_Bhv"),
];

/// Tools that belong together. A package registers its own, which is all it takes for them to be offered:
/// `r.service::<dyn ToolSource>(Arc::new(MapTools))`. Several can be in one group.
pub trait ToolSource: Send + Sync {
    /// One of [`GROUPS`]. `None` for tools that are always offered.
    fn group(&self) -> Option<&'static str>;

    fn tools(&self) -> Vec<Tool>;

    /// Always offered, whatever the group.
    fn resources(&self) -> Vec<Resource> {
        Vec::new()
    }

    /// Whether this project can use the tools, for a group on Auto. By default it needs the editor that is called like the
    /// group in [`editors`].
    fn is_available(&self, project: &Project) -> bool {
        self.group().is_none_or(|group| editors::is_ready(project, group))
    }
}

/// A reference text that a client can attach to a conversation instead of calling a tool.
pub struct Resource {
    /// `smithbox://params/{param}`: what is in braces is an argument, and makes it a template.
    pub uri: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub mime_type: &'static str,
    pub read: fn(&ToolCall) -> ToolResult<String>,
}

impl Resource {
    /// The text around the argument, and its name.
    fn template(&self) -> Option<(&'static str, &'static str, &'static str)> {
        let (before, rest) = self.uri.split_once('{')?;
        let (name, after) = rest.split_once('}')?;
        Some((before, name, after))
    }

    pub(super) fn is_template(&self) -> bool {
        self.template().is_some()
    }

    /// The name and value of the argument in a URI of this kind, both empty when it takes none.
    pub(super) fn matches(&self, uri: &str) -> Option<(&'static str, String)> {
        let Some((before, name, after)) = self.template() else {
            return (uri == self.uri).then_some(Default::default());
        };
        let value = uri.strip_prefix(before)?.strip_suffix(after)?;
        (!value.is_empty() && !value.contains('/')).then(|| (name, percent_decoded(value)))
    }
}

fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = tail.get(..2).filter(|_| *first == b'%').and_then(|hex| std::str::from_utf8(hex).ok());
        match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => (bytes.push(byte), rest = &tail[2..]),
            None => (bytes.push(*first), rest = tail),
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// How the user has set a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// With the editor, or while no project is ready: a client that connects early still sees the tools.
    Auto,
    On,
    Off,
}

/// The numbers are what `Enum.TryParse` takes as well.
fn mode(shared: &Shared, group: &str) -> Mode {
    let settings = shared.get::<Settings>();
    let text = settings.program.Mcp_Tool_Groups.get(group).map(|text| text.trim().to_ascii_lowercase());
    match text.as_deref() {
        Some("on" | "1") => Mode::On,
        Some("off" | "2") => Mode::Off,
        _ => Mode::Auto,
    }
}

/// Made once, when the server starts.
pub(super) struct Catalog {
    sources: Vec<Arc<dyn ToolSource>>,
    /// By name, with the index of the source.
    tools: IndexMap<&'static str, (Arc<Tool>, usize)>,
    pub resources: Vec<Resource>,
}

impl Catalog {
    pub fn new(shared: &Shared) -> Self {
        let mut sources = shared.services::<dyn ToolSource>();
        // Only there is no user who could close the program
        if shared.get::<CaptureMode>().active {
            sources.push(Arc::new(Shutdown));
        }
        let place = |source: &Arc<dyn ToolSource>| {
            let group = source.group()?;
            Some(GROUPS.iter().position(|(key, _)| *key == group).unwrap_or(GROUPS.len()))
        };
        sources.sort_by_key(place);
        let (mut tools, mut resources) = (IndexMap::new(), Vec::new());
        for (index, source) in sources.iter().enumerate() {
            for tool in source.tools() {
                let name = tool.name;
                if tools.insert(name, (Arc::new(tool), index)).is_some() {
                    tracing::error!("Two MCP tools are called {name}");
                }
            }
            resources.extend(source.resources());
        }
        Self { sources, tools, resources }
    }

    pub fn has(&self, tool: &str) -> bool {
        self.tools.contains_key(tool)
    }

    pub fn find(&self, name: &str) -> Option<&Arc<Tool>> {
        self.tools.get(name).map(|(tool, _)| tool)
    }

    /// Which sources are offered with this project, or while none is ready.
    fn enabled_in(&self, shared: &Shared, project: Option<&Project>) -> Vec<bool> {
        let is_enabled = |source: &Arc<dyn ToolSource>| match source.group().map(|group| mode(shared, group)) {
            None | Some(Mode::On) => true,
            Some(Mode::Off) => false,
            Some(Mode::Auto) => project.is_none_or(|project| source.is_available(project)),
        };
        self.sources.iter().map(is_enabled).collect()
    }

    fn enabled(&self, call: &ToolCall) -> ToolResult<Vec<bool>> {
        let shared = &call.host().shared;
        match call.read(|project| Ok(self.enabled_in(shared, Some(project)))) {
            Err(_) if call.project().is_err() => Ok(self.enabled_in(shared, None)),
            enabled => enabled,
        }
    }

    /// The groups whose tools are offered with this project.
    pub fn enabled_groups(&self, shared: &Shared, project: Option<&Project>) -> Vec<&'static str> {
        let enabled = self.sources.iter().zip(self.enabled_in(shared, project)).filter(|(_, enabled)| *enabled);
        let mut groups: Vec<_> = enabled.filter_map(|(source, _)| source.group()).collect();
        groups.dedup();
        groups
    }

    pub fn all(&self) -> impl Iterator<Item = Arc<Tool>> + '_ {
        self.tools.values().map(|(tool, _)| tool.clone())
    }

    /// The tools that are offered now.
    pub fn offered(&self, call: &ToolCall) -> ToolResult<Vec<Arc<Tool>>> {
        let enabled = self.enabled(call)?;
        Ok(self.tools.values().filter(|(_, source)| enabled[*source]).map(|(tool, _)| tool.clone()).collect())
    }

    /// Why a tool isn't offered. A client may call it all the same, because it saw the list before that changed.
    pub fn refusal(&self, call: &ToolCall, name: &str) -> ToolResult<Option<String>> {
        let source = self.tools.get(name).map(|(_, source)| *source);
        let Some((source, group)) = source.and_then(|source| Some((source, self.sources[source].group()?))) else {
            return Ok(None);
        };
        if self.enabled(call)?[source] {
            return Ok(None);
        }
        Ok(Some(match mode(&call.host().shared, group) {
            Mode::Off => format!(
                "The '{group}' tools are turned off in Smithbox (Settings > System > MCP Server > Tool Groups). \
                Ask the user to set them to Auto or On."
            ),
            _ => format!(
                "The open project has no editor for the '{group}' tools. Call get_status to see which editors it has."
            ),
        }))
    }
}
