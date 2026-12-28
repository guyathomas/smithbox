use super::*;
use std::collections::HashSet;

pub(super) fn list_behavior_files(c: &ToolCall) -> ToolResult<Value> {
    let binders = havok::binders(c, Category::Behavior)?;
    Ok(json!({"count":binders.len(),"binders":binders}))
}
pub(super) fn list_behavior_graphs(c: &ToolCall) -> ToolResult<Value> {
    let binder = havok::Binder::open(c, Category::Behavior)?;
    let files = binder.files(c, c.flag("allFiles").unwrap_or_default())?;
    Ok(json!({"binder":binder.name,"count":files.len(),"files":files}))
}

pub(super) fn get_behavior_names(c: &ToolCall) -> ToolResult<Value> {
    read(c, |_, file, g| {
        let role = match c.text("table").trim().to_ascii_lowercase().as_str() {
            "event" | "events" => IndexRole::Event,
            "variable" | "variables" => IndexRole::Variable,
            "property" | "properties" | "characterproperties" => IndexRole::CharacterProperty,
            "animation" | "animations" => IndexRole::Animation,
            _ => return Err(ToolError::new("table must be 'events', 'variables', 'properties' or 'animations'.")),
        };
        let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
        let b = g.behavior();
        let names = b
            .names(role)
            .map(|names| {
                names
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.to_lowercase().contains(&filter))
                    .map(|(i, s)| json!({"index":i,"name":s}))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(json!({"binder":file.binder,"file":file.name,"table":format!("{role:?}"),"count":names.len(),"names":names}))
    })
}

pub(super) fn list_behavior_nodes(c: &ToolCall) -> ToolResult<Value> {
    let unnamed = c.flag("includeUnnamed").unwrap_or(false);
    let class = c.trimmed("class").unwrap_or_default().to_lowercase();
    let name = c.trimmed("nameFilter").unwrap_or_default().to_lowercase();
    let offset = c.integer("offset").max(0);
    read(c, |_, file, g| {
        let nodes = g
            .refs
            .all
            .iter()
            .filter(|n| unnamed || n.name.is_some())
            .filter(|n| n.class.to_lowercase().contains(&class))
            .filter(|n| n.name.as_deref().unwrap_or_default().to_lowercase().contains(&name))
            .collect::<Vec<_>>();
        let page = nodes
            .iter()
            .skip(offset as usize)
            .take(c.limit("limit", 1000))
            .map(|n| json!({"node":n.key,"class":n.class,"name":n.name}))
            .collect::<Vec<_>>();
        Ok(json!({"binder":file.binder,"file":file.name,"total":nodes.len(),"offset":offset,"nodes":page}))
    })
}

pub(super) fn get_behavior_node(c: &ToolCall) -> ToolResult<Value> {
    read(c, |_, file, g| {
        let target = g.refs.find(c.text("node"))?;
        let fields = havok::describe(g.doc.document(), &g.refs, target)?;
        let b = g.behavior();
        let states = (target.class == "hkbStateMachine")
            .then(|| b.state_names(&target.place).map(|(id, name)| json!({"id":id,"name":name})).collect::<Vec<_>>());
        let mut seen = HashSet::new();
        let parents = g
            .symbols
            .parents(&target.place)
            .map(|p| g.refs.display(b.document, p))
            .filter(|s| seen.insert(s.clone()))
            .take(64)
            .collect::<Vec<_>>();
        Ok(json!({"binder":file.binder,"file":file.name,"node":target.key,"class":target.class,"fields":fields,
          "states":states,"referencedBy":(!parents.is_empty()).then_some(parents)}))
    })
}

pub(super) fn set_behavior_node_fields(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let file = File::open(c, Category::Behavior)?;
    change_at(c, file.project, |p| {
        let refs = Graph::new(p, &file)?.refs;
        havok::set_fields(c, p, &file, refs.find(c.text("node"))?, "node")
    })
}

pub(super) fn select_behavior_file(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c, Category::Behavior)?;
    c.navigate(|p| {
        let refs = Graph::new(p, &file)?.refs;
        let node = c.trimmed("node").map(|text| refs.find(text)).transpose()?;
        file.select(p, node.map(|n| &n.place))?;
        Ok(json!({"opened":format!("{} / {}",file.binder,file.name),"selected":node.map(|n|&n.key),
           "note":"Shown in the Behavior Editor."}))
    })
}
