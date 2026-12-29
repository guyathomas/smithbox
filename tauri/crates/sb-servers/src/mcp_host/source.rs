//! A group can have several providers, for example regular editor tools and
//! renders of its viewport. Unconditional resources belong to one provider.
use super::{editors, Resource, Tool, ToolSource};
use sb_contract::{Project, Registry};
use std::sync::Arc;

pub(super) struct Group {
    name: Option<&'static str>,
    tools: fn() -> Vec<Tool>,
    texts: fn() -> Vec<Resource>,
    ready: Option<fn(&Project) -> bool>,
}

impl Group {
    pub fn new(name: &'static str, tools: fn() -> Vec<Tool>) -> Self {
        Self { name: Some(name), tools, texts: Vec::new, ready: None }
    }

    pub fn always(tools: fn() -> Vec<Tool>) -> Self {
        Self { name: None, tools, texts: Vec::new, ready: None }
    }

    pub fn reference(mut self, texts: fn() -> Vec<Resource>) -> Self {
        self.texts = texts;
        self
    }

    pub fn when(mut self, ready: fn(&Project) -> bool) -> Self {
        self.ready = Some(ready);
        self
    }

    pub fn register(self, r: &mut Registry) {
        r.service::<dyn ToolSource>(Arc::new(self))
    }
}

impl ToolSource for Group {
    fn group(&self) -> Option<&'static str> {
        self.name
    }

    fn tools(&self) -> Vec<Tool> {
        (self.tools)()
    }

    fn resources(&self) -> Vec<Resource> {
        (self.texts)()
    }

    fn is_available(&self, p: &Project) -> bool {
        self.ready.map_or_else(|| self.name.is_none_or(|n| editors::is_ready(p, n)), |ready| ready(p))
    }
}

/// Reference resources are plain UTF-8. Tool replies go through Reply,
/// which applies the same serialization rule.
pub(super) fn compact(mut value: serde_json::Value) -> String {
    super::tool::remove_nulls(&mut value);
    value.to_string()
}

/// Resolve edits only after the editor's transient preview has been
/// withdrawn. Execute would otherwise do so after we computed our targets.
pub(super) fn change<T>(
    call: &super::ToolCall,
    run: impl FnOnce(&mut Project) -> super::ToolResult<T>,
) -> super::ToolResult<T> {
    use sb_edit::Edit;
    call.require_edits()?;
    call.edit(|project| {
        project.take_back()?;
        run(project)
    })
}

pub(super) use super::tool::current;

pub(super) fn change_at<T>(
    call: &super::ToolCall,
    id: sb_contract::ProjectId,
    run: impl FnOnce(&mut Project) -> super::ToolResult<T>,
) -> super::ToolResult<T> {
    use sb_edit::Edit;
    call.require_edits()?;
    call.edit_at(id, |p| {
        p.take_back()?;
        run(p)
    })
}
pub(super) fn status(status: sb_contract::VanillaStatus) -> &'static str {
    use sb_contract::VanillaStatus::*;
    match status {
        Added => "added",
        Modified => "modified",
        Unchanged => "unchanged",
        _ => "unknown",
    }
}

pub(super) fn components<const N: usize>(text: &str) -> Option<[f32; N]> {
    let mut parts = text.split([',', ' ', ';']).filter(|s| !s.is_empty());
    let mut values = [0.; N];
    for value in &mut values {
        *value = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(values)
}
pub(super) fn vector(values: &[f32]) -> String {
    values.iter().copied().map(sb_params::format_f32).collect::<Vec<_>>().join(", ")
}

/// Publishing an export is the only operation here under the project lock.
/// Staging, decoding and compression run before this, on the caller's thread.
pub(super) fn publish(
    c: &super::ToolCall,
    project: sb_contract::ProjectId,
    staged: sb_settings::StagedFile,
) -> super::ToolResult<()> {
    c.read_at(project, |_| {
        c.require_file_access()?;
        staged.commit(true)?;
        Ok(())
    })
}
