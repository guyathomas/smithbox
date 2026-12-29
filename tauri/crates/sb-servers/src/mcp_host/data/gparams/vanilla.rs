use super::*;
use sb_contract::VanillaStatus;
pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let opened = File::load(c)?;
    c.read(|p|{
        let doc=opened.doc(p)?;
        let file=&doc.file.name;
        let Some(original)=doc.vanilla() else{return Ok(json!({"editor":"gparams","file":file,"status":"added","message":"The game has no such file."}))};
        let limit=c.limit("limit",2000);
        if let Some(item)=c.trimmed("item"){
            let (id,g)=group(doc,item)?;
            let fields=g.fields.iter().filter_map(|&key|{
                let state=status(doc.status(key));
                if state=="unchanged"{return None}
                Some(json!({"field":doc.field(key)?.key,"status":state}))
            }).take(limit).collect::<Vec<_>>();
            let removed=original.params.iter().find(|v|v.key==g.key).map(|v|{
                v.fields.iter().filter(|f|doc.field_by_key(id,&f.key).is_none()).take(limit).map(|f|&f.key).collect::<Vec<_>>()
            });
            return Ok(json!({"editor":"gparams","file":file,"item":g.key,"status":status(doc.status(id)),"fields":fields,"removedFields":removed}))
        }
        let keys=|state|doc.groups().iter().filter(|&&id|doc.status(id)==state).filter_map(|&id|Some(&doc.group(id)?.key)).collect::<Vec<_>>();
        let mut added=keys(VanillaStatus::Added);
        let mut modified=keys(VanillaStatus::Modified);
        let mut removed=original.params.iter().filter(|g|doc.group_by_key(&g.key).is_none()).map(|g|&g.key).collect::<Vec<_>>();
        let counts=json!({"added":added.len(),"modified":modified.len(),"removed":removed.len()});
        for list in [&mut added,&mut modified,&mut removed]{list.truncate(limit);}
        Ok(json!({"editor":"gparams","file":file,"added":added,"modified":modified,"removed":removed,"counts":counts}))
    })
}
pub(super) fn revert(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let opened = File::load(c)?;
    change_at(c, opened.0, |p| {
        let doc = opened.doc(p)?;
        let file = doc.file.name.clone();
        let vanilla =
            doc.vanilla().ok_or_else(|| ToolError::new(format!("The game has no {file}; nothing to revert to.")))?;
        if let Some(action) = GparamEdit::import_file(p, doc.id, (**vanilla).clone())? {
            p.execute(Part.history(p, c)?, Box::new(action)).map_err(refused)?;
        }
        Ok(json!({"reverted":true,"file":file}))
    })
}
