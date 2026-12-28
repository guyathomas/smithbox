//! Composition, usage and diagnostics from the same data as the FaceGen Editor.
mod catalog;
use super::super::{source::Group, Kind, Tool, ToolCall, ToolError, ToolResult};
use ed_facegen::facegen_core::{FaceCheck, FaceParams, FaceView};
use ed_preview::composition::{FieldRow, Sex};
use sb_contract::{Project, Registry};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) fn register(r: &mut Registry) {
    Group::new("faces", catalog::tools).when(available).register(r);
}

fn available(p: &Project) -> bool {
    p.parts.get::<FaceView>().is_ok()
}

fn params(p: &Project) -> ToolResult<FaceParams<'_>> {
    if !available(p) {
        return Err(ToolError::new("The FaceGen Editor is not enabled for this project."));
    }
    FaceParams::of(p).ok().filter(|f| f.referenced().is_some()).ok_or_else(|| {
        ToolError::new("The project has no face param (FaceParam or FaceGenParam), or its params aren't loaded.")
    })
}
fn get_face(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let params=params(p)?;
        let referenced=params.referenced().ok_or_else(||ToolError::new("The face params aren't loaded."))?;
        let doc=match c.trimmed("param"){
            Some(name)=>params.named(name).ok_or_else(||{
                let names=params.docs().map(|d|d.name.as_str()).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("'{}' is not a face param. Use one of: {names}.",c.text("param")))
            })?,
            None=>referenced,
        };
        let id=c.integer("id");
        let face=FieldRow::with_id(doc,id).ok_or_else(||ToolError::new(format!("{} has no row {id}.",doc.name)))?;
        let usage=params.users();
        let users=(doc.id==referenced.id).then(||usage.of(id));
        let female=match c.text("body").trim().to_ascii_lowercase().as_str(){
            "female"=>true,"male"=>false,
            ""=>users.and_then(|u|u.first()).and_then(|u|u.row().value("npcPlayerSex")?.to_i32().ok())==Some(0),
            _=>return Err(ToolError::new("body must be 'female' or 'male'."))
        };
        let users=users.map(|rows|rows.iter().take(300).map(|u|{
            let row=u.row();
            json!({"param":u.doc.name,"row":row.id(),"name":row.name().filter(|s|!s.is_empty())})
        }).collect::<Vec<_>>());
        let sex=if female{Sex::Female}else{Sex::Male};
        let parts=params.faces.parts(face,sex).into_iter().map(|item|json!({
            "field":item.field,"value":item.value,"model":item.model,
            "fallback":item.is_fallback.then_some(true),"body":item.body
        })).collect::<Vec<_>>();
        Ok(json!({"param":doc.name,"id":id,"name":face.name().filter(|s|!s.is_empty()),"body":if female{"female"}else{"male"},
            "users":users,"usersNote":users.is_none().then(||format!("Characters point at {}, not {}.",referenced.name,doc.name)),
            "parts":parts}))
    })
}
fn check_faces(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let params=params(p)?;
        let result=FaceCheck::run(&params);
        let mut by_kind=BTreeMap::new();
        let mut issues=vec![];
        let limit=c.limit("limit",2000);
        for issue in &result.issues{
            let kind=format!("{:?}",issue.kind);
            *by_kind.entry(kind.clone()).or_insert(0usize)+=1;
            if issues.len()<limit{
                let row=&issue.doc.param().rows()[issue.index];
                issues.push(json!({"kind":kind,"param":issue.doc.name,"row":row.id,"name":row.name.as_ref().filter(|n|!n.is_empty()),
                    "face":issue.face.filter(|id|*id>=0),"detail":issue.detail}));
            }
        }
        Ok(json!({"faces":result.faces,"unusedFaces":result.unused,"issueCount":result.issues.len(),"byKind":by_kind,"issues":issues}))
    })
}
