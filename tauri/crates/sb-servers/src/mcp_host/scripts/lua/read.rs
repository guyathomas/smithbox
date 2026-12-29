use super::*;

pub(super) fn list_lua_files(c: &ToolCall) -> ToolResult<Value> {
    let name = c.text("filter").trim().to_lowercase();
    let kind = c.trimmed("kind");
    let offset = c.integer("offset").max(0) as usize;
    c.read(|p| {
        let files = bank(p)?
            .containers()
            .filter(|file| {
                file.name.to_lowercase().contains(&name)
                    && kind.is_none_or(|k| format!("{:?}", file.kind).eq_ignore_ascii_case(k))
            })
            .collect::<Vec<_>>();
        let total = files.len();
        let page = files
            .into_iter()
            .skip(offset)
            .take(c.limit("limit", 1000))
            .map(|file| {
                json!({
                    "name":file.name,"kind":format!("{:?}",file.kind),"path":file.path.as_str(),
                    "inProject":(file.origin==Origin::Project).then_some(true),
                    "scripts":file.is_read().then_some(file.scripts().len()),
                    "modified":(p.documents().is_unsaved(file.doc)||file.is_reverting).then_some(true)
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"total":total,"offset":offset,"files":page}))
    })
}

pub(super) fn list_lua_scripts(c: &ToolCall) -> ToolResult<Value> {
    let file = File::required(c)?;
    c.read_at(file.project, |p| {
        let bank = bank(p)?;
        let file = bank.container(file.doc)?;
        let scripts = bank
            .scripts_of(file)
            .map(|s| {
                json!({"entry":s.entry_name,"kind":format!("{:?}",s.kind),"goalId":s.goal_id,
            "character":s.character,"modified":s.is_unsaved().then_some(true)})
            })
            .collect::<Vec<_>>();
        Ok(json!({"file":file.name,"kind":format!("{:?}",file.kind),"scripts":scripts}))
    })
}

pub(super) fn get_lua_script(c: &ToolCall) -> ToolResult<Value> {
    let target = Target::required(c)?;
    target.load(c)?;
    let (text, modified, bytecode, incomplete) = c.read_at(target.project, |p| {
        let s = bank(p)?.script(target.id)?;
        let text = s.text().ok_or_else(|| ToolError::new("The Lua script changed. Read it again."))?;
        Ok((text.clone(), s.is_unsaved(), s.is_bytecode(), s.is_incomplete))
    })?;
    let words = c.host().shared.get::<Localization>();
    let total = text.as_str().split('\n').count();
    let start = (c.integer("startLine").max(1) as usize).min(total);
    let count = c.limit("lineCount", 2000);
    let numbered = c.flag("lineNumbers").unwrap_or_default();
    let lines = text
        .as_str()
        .split('\n')
        .skip(start - 1)
        .take(count)
        .enumerate()
        .map(|(i, l)| {
            let line = l.trim_end_matches('\r');
            if numbered {
                format!("{:5}: {line}", start + i)
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "file":target.file,"entry":target.entry,"totalLines":total,
        "startLine":start,"endLine":start+lines.len()-1,
        "modified":modified.then_some(true),"decompiled":bytecode.then_some(true),
        "saveProblem":text.save_problem(&words,incomplete),"text":lines.join("\n")
    }))
}

pub(super) fn search_lua(c: &ToolCall) -> ToolResult<Value> {
    let wanted = c.text("text").to_lowercase();
    if wanted.is_empty() {
        return Err(ToolError::new("A search text is required."));
    }
    let file = c.trimmed("file").map(|file| File::open(c, file)).transpose()?;
    let (project, scripts) = c.read(|p| {
        if let Some(file) = &file {
            current(p, file.project)?;
        }
        let bank = bank(p)?;
        let mut targets = vec![];
        for container in bank.containers().filter(|f| file.as_ref().is_none_or(|file| file.doc == f.doc)) {
            for s in bank.scripts_of(container) {
                if file.is_some() || s.text().is_some() {
                    targets.push(Target::new(p, container, s));
                }
            }
        }
        Ok((p.id, targets))
    })?;
    let mut results = vec![];
    let mut more = false;
    'next: for target in &scripts {
        if c.is_cancelled() {
            return Err(sb_contract::AppError::cancelled().into());
        }
        let Ok(body) = target.load(c) else { continue };
        for (index, line) in body.as_str().split('\n').enumerate() {
            if !line.to_lowercase().contains(&wanted) {
                continue;
            }
            if results.len() >= 200 {
                more = true;
                break 'next;
            }
            results.push(json!({"file":target.file,"entry":target.entry,"line":index+1,"text":line.trim()}));
        }
    }
    c.read_at(project, |_| Ok(()))?;
    Ok(json!({"searched":scripts.len(),"hits":results.len(),"truncated":more.then_some(true),"results":results}))
}
