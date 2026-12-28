use super::*;
use ed_map::check_search::{self as checks, Severity};
use sb_contract::VanillaStatus;

pub(super) fn check(c: &ToolCall) -> ToolResult<Checked> {
    c.read(|p| {
        view(p)?;
        let session = session(p)?;
        let files = if let Some(file) = c.trimmed("file") {
            vec![loaded(p, file)?.name().to_owned()]
        } else {
            session.maps().iter().map(|map| map.name().to_owned()).collect()
        };
        let issues = checks::check_maps(p, Some(&files))?
            .into_iter()
            .map(|problem| {
                let location = session.find(&problem.map).map(|map| map.name_of(problem.object).into_owned());
                Issue {
                    severity: match problem.severity {
                        Severity::Error => IssueSeverity::Error,
                        Severity::Warning => IssueSeverity::Warning,
                    },
                    file: Some(problem.map),
                    location,
                    kind: format!("{:?}", problem.kind),
                    message: problem.message,
                }
            })
            .collect();
        Ok(Checked { files, issues })
    })
}

struct Vanilla {
    project: ProjectId,
    doc: DocId,
    changes: u64,
    has_game: bool,
}

impl Vanilla {
    fn read(c: &ToolCall) -> ToolResult<Self> {
        let (project, doc, changes) = c.read(|p| {
            let map = loaded(p, c.text("file"))?;
            Ok((p.id, map.id(), map.changes()))
        })?;
        let has_game = checks::read_vanilla(&TaskContext::detached(c.host(), Some(project)), doc)?;
        Ok(Self { project, doc, changes, has_game })
    }
    fn map<'a>(&self, p: &'a Project) -> ToolResult<&'a OpenMap> {
        let map = session(p)?.map(self.doc)?;
        if map.view() != view(p)? {
            return Err(ToolError::new("The Map Editor view changed while reading the game's map."));
        }
        if map.changes() != self.changes {
            return Err(ToolError::new(
                "The map changed while reading the game's map. Review the object and try again.",
            ));
        }
        Ok(map)
    }
}

enum Match<'a> {
    Live(Entity<'a>),
    Removed(usize, checks::VanillaEntry),
}

// These two tools accept an unqualified name. An event, part or deleted object
// may have that same name. Both tools must resolve it to the same unique entry.
fn unique<'a>(p: &Project, map: &'a OpenMap, item: &str) -> ToolResult<Match<'a>> {
    let live = entities(map, "")?.filter(|e| e.entry.name().eq_ignore_ascii_case(item)).map(Match::Live);
    let removed = checks::removed_entries(p, map.id())?
        .into_iter()
        .filter(|(_, e)| e.entry.name().eq_ignore_ascii_case(item))
        .map(|(place, gone)| Match::Removed(place, gone));
    let mut matches = live.chain(removed);
    let first = matches.next().ok_or_else(|| {
        ToolError::new(format!("{} has no object '{item}', and the game's map doesn't either.", map.name()))
    })?;
    if matches.next().is_some() {
        return Err(ToolError::new(format!(
            "'{item}' is ambiguous in {}. Choose the object in the Map Editor.",
            map.name()
        )));
    }
    Ok(first)
}

fn compare_item(p: &Project, map: &OpenMap, item: &str, limit: usize) -> ToolResult<Value> {
    match unique(p, map, item)? {
        Match::Live(found) => {
            let status = checks::vanilla_status(p, map, found.id);
            let diffs =
                if status == VanillaStatus::Modified { checks::vanilla_differences(p, found.id)? } else { Vec::new() };
            let fields = diffs
                .into_iter()
                .take(limit)
                .map(|d| {
                    json!({
                        "field": d.path.to_string(),
                        "current": checks::short_text(&d.left),
                        "vanilla": checks::short_text(&d.right),
                        "revertable": actions::can_set(found.entry, &d.path),
                    })
                })
                .collect::<Vec<_>>();
            Ok(json!({
                "editor": "maps", "file": map.name(), "item": found.entry.name(),
                "status": source::status(status), "fields": fields,
            }))
        }
        Match::Removed(_, gone) => Ok(json!({
            "editor": "maps", "file": map.name(), "item": gone.entry.name(),
            "status": "removed", "type": gone.entry.kind().name,
        })),
    }
}

pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let target = Vanilla::read(c)?;
    let limit = c.limit("limit", 1000);
    c.read_at(target.project, |p| {
        let map = target.map(p)?;
        if !target.has_game {
            return Ok(json!({
                "editor": "maps", "file": map.name(), "status": "added",
                "message": "The game has no such map.",
            }));
        }
        if let Some(item) = c.trimmed("item") {
            return compare_item(p, map, item, limit);
        }
        let (mut added, mut modified) = (Vec::new(), Vec::new());
        let (mut count_added, mut count_modified) = (0usize, 0usize);
        for found in entities(map, "")? {
            let (list, count) = match checks::vanilla_status(p, map, found.id) {
                VanillaStatus::Added => (&mut added, &mut count_added),
                VanillaStatus::Modified => (&mut modified, &mut count_modified),
                _ => continue,
            };
            *count += 1;
            if list.len() < limit {
                list.push(json!({"name": found.entry.name(), "kind": found.label, "type": found.entry.kind().name}));
            }
        }
        let removed = checks::removed_entries(p, map.id())?;
        let counts = json!({"added": count_added, "modified": count_modified, "removed": removed.len()});
        let removed = removed
            .into_iter()
            .take(limit)
            .map(|(_, e)| json!({"name": e.entry.name(), "type": e.entry.kind().name}))
            .collect::<Vec<_>>();
        Ok(json!({
            "editor": "maps", "file": map.name(), "added": added, "modified": modified,
            "removed": removed, "counts": counts,
        }))
    })
}

pub(super) fn revert(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let item = c.trimmed("item").ok_or_else(|| ToolError::new("maps reverts one object: give 'item' (its name)."))?;
    let target = Vanilla::read(c)?;
    change_at(c, target.project, |p| {
        let map = target.map(p)?;
        editable(p, map.view())?;
        if !target.has_game {
            return Err(ToolError::new("The game has no such map."));
        }
        let (step, result) = match unique(p, map, item)? {
            Match::Live(found) => {
                if checks::vanilla_status(p, map, found.id) == VanillaStatus::Added {
                    return Err(ToolError::new(format!(
                        "The game's map has no '{}'; there's nothing to revert it to.",
                        found.entry.name()
                    )));
                }
                let fields = checks::vanilla_differences(p, found.id)?
                    .into_iter()
                    .filter(|d| actions::can_set(found.entry, &d.path))
                    .map(|d| d.path.to_string())
                    .collect::<Vec<_>>();
                let Some(step) = checks::revert(p, &[found.id], None).map_err(refused)? else {
                    return Ok(
                        json!({"reverted":false,"message":format!("{} has no fields that differ from the game's (or none that can be reverted).",found.entry.name())}),
                    );
                };
                (step, json!({"reverted":true,"map":map.name(),"item":found.entry.name(),"fields":fields}))
            }
            Match::Removed(place, gone) => {
                let action = checks::restore(p, map.id(), &[place])
                    .map_err(refused)?
                    .ok_or_else(|| ToolError::new(format!("'{}' can't be restored.", gone.entry.name())))?;
                (action.step, json!({"reverted":true,"restored":true,"map":map.name(),"item":gone.entry.name()}))
            }
        };
        step.run(p).map_err(refused)?;
        Ok(result)
    })
}
