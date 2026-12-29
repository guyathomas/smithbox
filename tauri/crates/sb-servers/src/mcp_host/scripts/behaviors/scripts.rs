//! The paired HKS sources are ordinary text edits in the behavior history.
//! No script is evaluated by the tools.
use super::*;
use ed_havok::scripts::{self as hks, Paired, Script};

fn loaded(c: &ToolCall) -> ToolResult<File> {
    let file = File::open(c, Category::Behavior)?;
    c.read_at(file.project, |p| Graph::new(p, &file).map(|_| ()))?;
    let cx = TaskContext::detached(c.host(), Some(file.project));
    hks::load_paired(&cx, file.uid).map_err(refused)?;
    Ok(file)
}

fn paired<'a>(p: &'a Project, file: &File) -> ToolResult<Paired<'a>> {
    file.get(p)?;
    let pair = Paired::with(p, file.uid);
    if !pair.is_read() {
        return Err(ToolError::new("The scripts are still being read. Try again in a moment."));
    }
    Ok(pair)
}

fn script<'a>(c: &ToolCall, p: &'a Project, file: &File) -> ToolResult<&'a Script> {
    let name = c
        .trimmed("script")
        .ok_or_else(|| ToolError::new("A script name is required. Use list_behavior_scripts to see them."))?;
    let pair = paired(p, file)?;
    let all = || pair.entries.iter().filter_map(|e| pair.get(&e.path));
    all()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .or_else(|| all().find(|s| s.name.rsplit_once('.').is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(name))))
        .ok_or_else(|| {
            ToolError::new(format!("No script '{name}' is paired with this graph. Scripts: {}.", pair.names()))
        })
}

pub(super) fn list_behavior_scripts(c: &ToolCall) -> ToolResult<Value> {
    let file = loaded(c)?;
    c.read_at(file.project, |p| {
        let pair = paired(p, &file)?;
        let words = p.shared.get::<Localization>();
        let scripts = pair
            .entries
            .iter()
            .filter_map(|e| pair.get(&e.path))
            .map(|s| {
                let dirty = s.error.is_none() && p.documents().is_unsaved(s.doc);
                json!({"script":s.name,"path":s.path.as_str(),"error":s.error,
             "lines":s.text().as_str().split('\n').count(),"functions":s.text().functions().len(),
             "decompiled":(!s.is_text).then_some(true),"modified":dirty.then_some(true),
             "saveProblem":dirty.then(||s.problem(&words))})
            })
            .collect::<Vec<_>>();
        Ok(json!({"binder":file.binder,"file":file.name,"scripts":scripts}))
    })
}

pub(super) fn get_behavior_script(c: &ToolCall) -> ToolResult<Value> {
    let file = loaded(c)?;
    let (name, text, dirty) = c.read_at(file.project, |p| {
        let s = script(c, p, &file)?;
        Ok((s.name.clone(), s.text().clone(), s.error.is_none() && p.documents().is_unsaved(s.doc)))
    })?;
    let lines = text.as_str().split('\n');
    if let Some(find) = c.given("find").filter(|f| !f.is_empty()) {
        let needle = find.to_lowercase();
        let hits = lines
            .enumerate()
            .filter(|(_, s)| s.to_lowercase().contains(&needle))
            .take(300)
            .map(|(i, line)| json!({"line":i+1,"function":text.function_at(i),"text":line.trim()}))
            .collect::<Vec<_>>();
        return Ok(json!({"script":name,"find":find,"count":hits.len(),"hits":hits}));
    }
    let total = lines.clone().count();
    let start = (c.integer("startLine").max(1) as usize).min(total);
    let count = c.limit("lineCount", 2000);
    let output = lines
        .skip(start - 1)
        .take(count)
        .enumerate()
        .map(|(i, line)| format!("{:5}: {line}", start + i))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(json!({"script":name,"totalLines":total,"startLine":start,"endLine":total.min(start+count-1),
      "modified":dirty.then_some(true),"text":output}))
}

pub(super) fn edit_behavior_script(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let file = loaded(c)?;
    let (doc, name, before) = c.read_at(file.project, |p| {
        let s = script(c, p, &file)?;
        if let Some(error) = &s.error {
            return Err(ToolError::new(format!("{} could not be read: {error}", s.name)));
        }
        Ok((s.doc, s.name.clone(), s.text().clone()))
    })?;
    let body = before.as_str();
    let (updated, replaced) = if let Some(text) = c.given("text") {
        if c.given("find").is_some() {
            return Err(ToolError::new("Give either find/replace or text, not both."));
        }
        (text.replace("\r\n", "\n"), None)
    } else {
        let find = c.text("find").replace("\r\n", "\n");
        if find.is_empty() {
            return Err(ToolError::new("Give find (and replace), or text."));
        }
        let count = body.matches(&find).count();
        if count == 0 {
            return Err(ToolError::new(format!(
                "The text to replace was not found in {name} (case and whitespace must match)."
            )));
        }
        if count > 1 && c.flag("all") != Some(true) {
            return Err(ToolError::new(format!(
                "The text occurs {count} times in {name}. Give more surrounding text, or set all."
            )));
        }
        let replace = c.text("replace").replace("\r\n", "\n");
        (super::super::replace(body, &find, &replace, count)?, Some(count))
    };
    change_at(c, file.project, |p| {
        let s = script(c, p, &file)?;
        if s.doc != doc || !Arc::ptr_eq(s.text(), &before) {
            return Err(ToolError::new("The script changed. Read it again before editing."));
        }
        if updated == body {
            return Ok(json!({"changed":false,"message":"The script already has this text."}));
        }
        hks::set_text(p, history(p)?.view, doc, updated).map_err(refused)?;
        let problem = p.parts.get::<hks::Scripts>()?.get(doc)?.problem(&p.shared.get::<Localization>());
        Ok(json!({"script":name,"changed":true,"replaced":replaced,"saveProblem":problem}))
    })
}
