use super::*;
use std::fmt::Write;

pub(super) fn time_act_events(c: &ToolCall) -> ToolResult<String> {
    let def = c.read(|p| {
        let source = bank(p)?
            .sources(SourceKind::Character)
            .next()
            .ok_or_else(|| ToolError::new("The project has no character time acts loaded."))?;
        Ok(p.parts.get::<TimeActAssets>()?.def(&source.name).cloned())
    })?;
    let (def, template) = def
        .as_ref()
        .and_then(|d| d.template().map(|t| (d, t)))
        .ok_or_else(|| ToolError::new("The time act event templates for this game could not be found."))?;
    let mut output =
        "TIME ACT EVENT TYPES\ntype Name: parameter (type) [display name: description] [-> param or alias], ...\n"
            .to_owned();
    let mut events: Vec<_> = template.events.values().collect();
    events.sort_by_key(|e| e.id);
    for event in events {
        let _ = writeln!(output, "\n{} {}", event.id, event.name);
        for parameter in event.parameters.values().filter(|p| p.value_to_assert.is_none()) {
            let name = &parameter.name;
            let ty = format!("{:?}", parameter.param_type).to_ascii_lowercase();
            let _ = write!(output, "  {name} ({ty})");
            if let Some(note) = def.annotation(event.id, name) {
                let parts = [note.name.to_owned(), note.description.replace('\n', " ")];
                let label = parts.iter().filter(|s| !s.is_empty()).map(String::as_str).collect::<Vec<_>>().join(": ");
                if !label.is_empty() {
                    let _ = write!(output, " [{label}]");
                }
            }
            if let Some(meta) = def.field(event.id, name) {
                if !meta.param_ref.is_empty() {
                    let _ = write!(output, " -> {}", meta.param_ref);
                } else if !meta.alias.is_empty() {
                    let _ = write!(output, " -> {} alias", meta.alias);
                }
            }
            if let Some(entries) = parameter.enum_entries.as_ref().filter(|e| !e.is_empty()) {
                let names = entries.keys().take(40).cloned().collect::<Vec<_>>().join(", ");
                let _ = write!(output, " enum: {names}");
                if entries.len() > 40 {
                    output.push_str(", …");
                }
            }
            output.push('\n');
        }
    }
    Ok(output)
}
