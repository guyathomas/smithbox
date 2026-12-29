use super::*;
use std::collections::{HashMap, HashSet};

pub(super) fn list_esd_files(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.text("filter").trim().to_lowercase();
    let kind = c.trimmed("kind");
    c.read(|p| {
        let files: Vec<_> = bank(p)?
            .containers()
            .filter(|c| {
                c.name.to_lowercase().contains(&filter) && kind.is_none_or(|k| c.kind.name().eq_ignore_ascii_case(k))
            })
            .map(|f| {
                json!({"name":f.name,"kind":f.kind.name(),"binder":f.is_binder.then_some(true),
                "inProject":(f.origin==Origin::Project).then_some(true),"esds":f.is_read().then_some(f.files().len()),
                "modified":dirty(p,f).then_some(true)})
            })
            .collect();
        Ok(json!({"count":files.len(),"files":files}))
    })
}

pub(super) fn get_esd(c: &ToolCall) -> ToolResult<Value> {
    let open = File::open(c)?;
    c.read_at(open.project, |p| {
        let at = open.get(c, p)?;
        let Some(machine) = c.trimmed("machine") else {
            let esds: Vec<_> = bank(p)?.files_of(at.container).map(|f| &f.name).collect();
            let mut entries: Vec<_> = at.model.machines().iter().collect();
            entries.sort_by_key(|(id, _)| **id);
            let machines: Vec<_> = entries
                .into_iter()
                .map(|(id, states)| {
                    json!({"id":machine_label(*id),
                "name":at.roles.machine_name(*id).filter(|n|!n.trim().is_empty()),"states":states.len()})
                })
                .collect();
            return Ok(json!({"file":at.container.name,"esds":esds,"esd":at.file.name,"machines":machines}));
        };
        let (id, machine) = at.machine(machine)?;
        let mut keys: Vec<_> = if let Some(key) = c.value("state").as_i64() {
            state(id, machine, key)?;
            vec![key]
        } else {
            machine.keys().copied().collect()
        };
        keys.sort_unstable();
        let mut read =
            Read { at: &at, counts: at.model.reference_counts(machine), seen: HashSet::new(), remaining: 65536 };
        let mut states = Vec::new();
        for key in keys {
            let s = &at.model[machine[&key]];
            let mut conditions = Vec::new();
            for (index, condition) in s.conditions.iter().enumerate() {
                conditions.push(read.condition(*condition, index.to_string())?);
            }
            states.push(json!({
                "id":key,"name":at.file.state_name(id,key).filter(|n|!n.is_empty()),
                "entry":read.commands(&s.entry),"exit":read.commands(&s.exit),"while":read.commands(&s.during),
                "conditions":conditions
            }));
        }
        Ok(json!({"file":at.container.name,"esd":at.file.name,"machine":machine_label(id),"states":states}))
    })
}

struct Read<'a, 'model> {
    at: &'a At<'model>,
    counts: HashMap<ConditionId, usize>,
    seen: HashSet<ConditionId>,
    remaining: usize,
}
impl Read<'_, '_> {
    fn commands(&self, list: &[CommandId]) -> Option<Vec<Value>> {
        (!list.is_empty()).then(||list.iter().enumerate().map(|(index,id)|{
            let cmd=&self.at.model[*id];
            let args:Vec<_>=cmd.args.iter().map(|a|expression(self.at.roles.catalog,a)).collect();
            json!({"index":index,"command":self.at.roles.command_name(cmd),"key":format!("{}:{}",cmd.bank,cmd.id),"args":args})
        }).collect())
    }
    fn condition(&mut self, id: ConditionId, path: String) -> ToolResult<Value> {
        // A file stores a graph. The wire format expands shared children into
        // trees, so both the depth and total visits need bounds.
        if self.seen.len() >= 48 || self.remaining == 0 {
            return Err(ToolError::new("This condition tree is too large to display. Try a single state."));
        }
        if !self.seen.insert(id) {
            return Err(ToolError::new(format!(
                "Condition {path} refers to an ancestor. The cycle cannot be shown as a tree."
            )));
        }
        self.remaining -= 1;
        let condition = &self.at.model[id];
        let mut children = Vec::new();
        for (i, child) in condition.subconditions.iter().enumerate() {
            children.push(self.condition(*child, format!("{path}.{i}"))?);
        }
        self.seen.remove(&id);
        Ok(json!({"path":path,"test":expression(self.at.roles.catalog,&condition.evaluator),"target":condition.target,
            "sharedBy":self.counts.get(&id).copied().filter(|n|*n>1),"pass":self.commands(&condition.pass),
            "sub":(!children.is_empty()).then_some(children)}))
    }
}

pub(super) fn select_esd_state(c: &ToolCall) -> ToolResult<Value> {
    let open = File::open(c)?;
    c.navigate(|p| {
        let at = open.get(c, p)?;
        let (id, machine) = at.machine(c.text("machine"))?;
        let key = c.value("state").as_i64();
        if let Some(key) = key {
            state(id, machine, key)?;
        }
        let selected = format!(
            "{} / {} / {}{}",
            at.container.name,
            at.file.name,
            machine_label(id),
            key.map_or_else(String::new, |k| format!(" / {k}"))
        );
        let view = view(p)?;
        EsdViews::select_file(p, view, at.file.id)?;
        EsdViews::select_machine(p, view, id)?;
        if let Some(key) = key {
            EsdViews::go_to_state(p, view, key)?;
        }
        Ok(json!({"selected":selected,"note":"Shown in the ESD Editor."}))
    })
}
