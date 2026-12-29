use super::*;
use ed_esd::esd_core::{
    checks::ProblemKind,
    compare::{same_file, Comparison},
};
use std::collections::{HashMap, HashSet};

pub(super) fn check(c: &ToolCall) -> ToolResult<Checked> {
    let open = c.trimmed("file").map(|_| File::open(c)).transpose()?;
    c.read(|p| {
        let bank = bank(p)?;
        let containers = if let Some(open) = open {
            current(p, open.project)?;
            vec![bank.container(open.doc)?]
        } else {
            bank.containers().filter(|f| dirty(p, f)).collect()
        };
        let mut result = Checked { files: Vec::new(), issues: Vec::new() };
        for container in containers {
            result.files.push(container.name.clone());
            let cat = bank.catalog.as_ref().and_then(|cat| cat.of(container.kind));
            let issue = |location: String, kind: &str, message: String| Issue {
                severity: if kind != "Undecoded" {
                    crate::mcp_host::IssueSeverity::Error
                } else {
                    crate::mcp_host::IssueSeverity::Warning
                },
                file: Some(container.name.clone()),
                location: Some(location),
                kind: kind.to_owned(),
                message,
            };
            for file in bank.files_of(container) {
                let model = match &file.content {
                    Ok(model) => model,
                    Err(error) => {
                        result.issues.push(issue(file.name.clone(), "Unreadable", error.message.clone()));
                        continue;
                    }
                };
                for pr in checks::check(model, cat) {
                    let (kind, message) = match pr.kind {
                        ProblemKind::MissingTarget(id) => (
                            "MissingTarget",
                            format!("A transition goes to state {id}, which machine {} doesn't have.", pr.machine),
                        ),
                        ProblemKind::MissingMachine(id) => {
                            ("MissingMachine", format!("A call goes to machine {id}, which this ESD doesn't have."))
                        }
                        ProblemKind::ArgCount { name, count, min, max } => {
                            ("ArgCount", format!("{name} is given {count} argument(s); it takes {min}–{max}."))
                        }
                        ProblemKind::Undecoded => ("Undecoded", "An expression could not be decoded.".to_owned()),
                    };
                    let location = format!("{} machine {} state {}", file.name, pr.machine, pr.state);
                    result.issues.push(issue(location, kind, message));
                }
            }
        }
        Ok(result)
    })
}

pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let open = File::open(c)?;
    let cx = TaskContext::detached(c.host(), Some(open.project));
    let game = ed_esd::merge::game_scripts(&cx, open.doc).map_err(refused)?;
    c.read_at(open.project,|p|{
        let bank=bank(p)?;
        let container=bank.container(open.doc)?;
        let Some(game)=game else{
            return Ok(json!({"editor":"esd","file":container.name,"status":"added","message":"The game has no such file."}));
        };
        let by_name:HashMap<_,_>=game.iter().map(|(name,entry)|(name.to_lowercase(),entry)).collect();
        let limit=c.limit("limit",1000);
        let mut live=HashSet::new();
        let mut files=Vec::new();
        for file in bank.files_of(container){
            let name=file.name.to_lowercase();
            live.insert(name.clone());
            let Some(model)=file.model() else{continue};
            let Some(Ok(original))=by_name.get(&name) else{
                files.push(json!({"esd":file.name,"status":"added"}));
                continue;
            };
            let compare=Comparison::new(model,original);
            let status=if same_file(model,original){"unchanged"}else{"modified"};
            let added:Vec<_>=model.machines().keys().filter(|k|original.machine(**k).is_none()).take(limit).collect();
            let removed:Vec<_>=original.machines().keys().filter(|k|model.machine(**k).is_none()).take(limit).collect();
            let modified:Vec<_>=model.machines().iter().filter_map(|(id,states)|{
                let base=original.machine(*id)?;
                (!compare.machine(states,base)).then_some(*id)
            }).take(limit).collect();
            files.push(json!({"esd":file.name,"status":status,"addedMachines":added,"modifiedMachines":modified,"removedMachines":removed}));
        }
        let removed:Vec<_>=game.keys().filter(|name|!live.contains(&name.to_lowercase())).take(limit).collect();
        Ok(json!({"editor":"esd","file":container.name,"esds":files,"removedEsds":removed}))
    })
}
