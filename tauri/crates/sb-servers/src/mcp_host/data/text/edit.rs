use super::*;
use ed_text::{
    text_core::{group_of, AddEntries, DeleteEntries, NewEntry, SetIds, SetTexts, TextAssets},
    ui::TextViews,
};
use sb_contract::Action;

pub(super) fn set_text(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let project = TextPart.read_file(c)?;
    change_at(c, project, |p| {
        TextPart.require(p)?;
        let (file, doc) = require_fmg(p.parts.get::<TextBanks>()?, c)?;
        let id = c.integer("id");
        let text = c.text("text");
        let old = doc.first_with_id(id);
        let result = json!({"changed":true,"added":old.is_none(),"path":file.file.path.as_str(),"fmg":doc.name,"id":id,
            "from":old.map(|i|&doc.entries()[i].text),"to":text});
        let action: Option<Box<dyn Action>> = if let Some(index) = old {
            SetTexts::new(p, vec![(doc.uids()[index], Some(text.into()))])?.map(|a| Box::new(a) as _)
        } else {
            let new = NewEntry { fmg: doc.id, id, text: Some(text.into()) };
            AddEntries::new(p, vec![new])?.map(|a| Box::new(a) as _)
        };
        let Some(action) = action else {
            return Ok(json!({"changed":false,"message":"The entry already has this text."}));
        };
        p.execute(history(p), action).map_err(refused)?;
        Ok(result)
    })
}

enum Operation {
    Delete,
    Change,
    Copy,
}
pub(super) fn delete_text(c: &ToolCall) -> ToolResult<Value> {
    edit(c, Operation::Delete)
}
pub(super) fn change_text_id(c: &ToolCall) -> ToolResult<Value> {
    edit(c, Operation::Change)
}
pub(super) fn duplicate_text(c: &ToolCall) -> ToolResult<Value> {
    edit(c, Operation::Copy)
}

fn edit(c: &ToolCall, operation: Operation) -> ToolResult<Value> {
    c.require_edits()?;
    let project = TextPart.read_file(c)?;
    change_at(c, project, |p| {
        TextPart.require(p)?;
        let history = history(p);
        let banks = p.parts.get::<TextBanks>()?;
        let (file, doc) = require_fmg(banks, c)?;
        let id = c.integer("id");
        let index = doc.first_with_id(id).ok_or_else(|| ToolError::new(format!("{} has no entry {id}.", doc.name)))?;
        let uid = doc.uids()[index];
        let mut targets = vec![];
        if c.flag("group") != Some(false) {
            if let Some(group) = group_of(banks, p.parts.get::<TextAssets>()?, uid) {
                targets.extend(group.into_iter().filter_map(|member| Some((member.fmg, member.index?))));
            }
        }
        if targets.is_empty() {
            targets.push((doc, index));
        }
        let fmgs = targets.iter().map(|(d, _)| &d.name).collect::<Vec<_>>();
        let uids = targets.iter().map(|(d, i)| d.uids()[*i]).collect::<Vec<_>>();
        let path = file.file.path.as_str();
        let new = c.integer("newId");
        if !matches!(operation, Operation::Delete) {
            if new == id {
                if matches!(operation, Operation::Copy) {
                    return Err(ToolError::new("The copy needs a different ID."));
                }
                return Ok(json!({"changed":false,"message":"The entry already has this ID."}));
            }
            let used = targets.iter().filter(|(d, _)| d.has_id(new)).map(|(d, _)| d.name.as_str()).collect::<Vec<_>>();
            if !used.is_empty() {
                return Err(ToolError::new(format!("ID {new} is already used in {}.", used.join(", "))));
            }
        }
        let mut nearby = None;
        let (action, result): (Option<Box<dyn Action>>, Value) = match operation {
            Operation::Delete => {
                if let Ok(views) = p.parts.get::<TextViews>() {
                    if let Some(shown) = views.get(history.view)?.active(p)?.filter(|u| uids.contains(u)) {
                        nearby = banks.find(shown).map(|(_, i)| i);
                    }
                }
                let result = json!({"path":path,"id":id,"deleted":fmgs});
                let action = DeleteEntries::new(p, uids.into_iter().rev().collect())?;
                (action.map(|a| Box::new(a) as _), result)
            }
            Operation::Change => {
                let result = json!({"changed":true,"path":path,"fromId":id,"id":new,"fmgs":fmgs});
                let action = SetIds::new(p, uids.into_iter().map(|u| (u, new)).collect())?;
                (action.map(|a| Box::new(a) as _), result)
            }
            Operation::Copy => {
                let result = json!({"path":path,"copiedFrom":id,"id":new,"fmgs":fmgs});
                let rows = targets
                    .iter()
                    .rev()
                    .map(|(d, i)| NewEntry { fmg: d.id, id: new, text: d.entries()[*i].text.clone() })
                    .collect();
                let action = AddEntries::new(p, rows)?;
                (action.map(|a| Box::new(a) as _), result)
            }
        };
        let action = action.ok_or_else(|| ToolError::new("There are no matching entries."))?;
        p.execute(history, action).map_err(refused)?;
        if let Some(index) = nearby {
            if let Err(error) = TextViews::select_near(p, history.view, index) {
                tracing::warn!(%error,"Could not select an entry after delete");
            }
        }
        Ok(result)
    })
}
