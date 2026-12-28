use super::*;
use sb_settings::Localization;
use std::collections::{HashMap, HashSet};

pub(super) fn check(c: &ToolCall) -> ToolResult<Checked> {
    let target = c.trimmed("file").map(|name| File::open(c, name)).transpose()?;
    c.read(|p| {
        let data = data(p)?;
        let files = match target {
            Some(open) => vec![open.get(p)?.file],
            None => data.files().iter().filter(|f| f.doc().is_some_and(|d| p.documents().is_unsaved(d))).collect(),
        };
        let words = p.shared.get::<Localization>();
        let mut report = Checked { files: Vec::new(), issues: Vec::new() };
        for file in files {
            report.files.push(file.name.clone());
            for (id, issue) in ed_emevd::tools::file_problems(p, file.id)? {
                let location = issue.line.map_or_else(|| format!("event {id}"), |n| format!("event {id}, line {n}"));
                let mut message = words.get(&issue.kind.key()).to_owned();
                if !issue.detail.is_empty() {
                    message.push_str(": ");
                    message.push_str(&issue.detail);
                }
                report.issues.push(Issue {
                    severity: crate::mcp_host::IssueSeverity::Warning,
                    file: Some(file.name.clone()),
                    location: Some(location),
                    kind: format!("{:?}", issue.kind),
                    message,
                });
            }
        }
        Ok(report)
    })
}

pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let open = File::required(c)?;
    let cx = TaskContext::detached(c.host(), Some(open.project));
    let vanilla = core::read_vanilla(&cx, open.id).map_err(refused)?;
    c.read_at(open.project,|p|{
        let o=open.get(p)?;
        let file=&o.file.name;
        let Some(original)=vanilla else {
            return Ok(json!({"editor":"emevd","file":file,"status":"added","message":"The game has no such file."}));
        };
        let mut base=HashMap::new();
        let mut order=Vec::new();
        for ev in &original.events {
            base.entry(ev.id).or_insert_with(||{order.push(ev.id);ev});
        }
        if let Some(item)=c.trimmed("item") {
            let id=item.parse::<i64>().map_err(|_|ToolError::new(format!("'{item}' is not an event ID.")))?;
            let ours=o.content.with_id(id).map(EventDoc::event);
            let theirs=base.get(&id).copied();
            let status=match (ours,theirs) {
                (None,None)=>"missing",
                (Some(_),None)=>"added",
                (None,Some(_))=>"removed",
                (Some(a),Some(b)) if core::same_event(a,b)=>"unchanged",
                _=>"modified"
            };
            return Ok(json!({"editor":"emevd","file":file,"item":id,"status":status,"instructions":ours.map(|ev|ev.instructions.len()),
                "vanillaInstructions":theirs.map(|ev|ev.instructions.len()),
                "restBehaviorChanged":ours.zip(theirs).is_some_and(|(a,b)|a.rest_behavior!=b.rest_behavior).then_some(true)}));
        }
        let mut ids=HashSet::new();
        let (mut added,mut modified)=(Vec::new(),Vec::new());
        for ev in o.content.events().iter().map(EventDoc::event) {
            ids.insert(ev.id);
            match base.get(&ev.id) {
                None=>added.push(json!(ev.id)),
                Some(old) if !core::same_event(ev,old)=>modified.push(json!(ev.id)),
                _=>{}
            }
        }
        let removed:Vec<_>=order.into_iter().filter(|id|!ids.contains(id)).map(Value::from).collect();
        let counts=json!({"added":added.len(),"modified":modified.len(),"removed":removed.len()});
        let limit=c.limit("limit",1000);
        Ok(json!({"editor":"emevd","file":file,
            "propertiesChanged":(!core::same_properties(o.content.head(),&original)).then_some(true),
            "added":listed(added,limit),"modified":listed(modified,limit),"removed":listed(removed,limit),"counts":counts}))
    })
}
