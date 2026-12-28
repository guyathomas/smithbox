use super::*;
use ed_model::check_diff::rules::{self, Issue, Place, Severity};
use sb_contract::ProjectType;
use sb_settings::{Localization, Settings};

fn kind(issue: &Issue) -> &'static str {
    match issue {
        Issue::Material { .. } => "MaterialOutOfRange",
        Issue::Node { .. } => "NodeOutOfRange",
        Issue::Layout { .. } => "LayoutOutOfRange",
        Issue::VertexBoneTable { .. } => "VertexBoneTableOutOfRange",
        Issue::VertexNode { .. } => "VertexNodeOutOfRange",
        Issue::FaceIndex { .. } => "FaceIndexOutOfRange",
        Issue::NoVertexBuffer { .. } => "VertexBufferMissing",
        Issue::ParentLoop { .. } => "ParentLoop",
        Issue::SiblingChain { .. } => "SiblingChain",
        Issue::NoSkeletons { .. } => "MissingSkeletonSet",
        Issue::SkeletonLink { .. } => "SkeletonLinkOutOfRange",
        Issue::Flver0Limit { .. } => "Flver0Limit",
        Issue::SharedDummyId { .. } => "DuplicateDummyReferenceID",
    }
}

fn name(words: &Localization, f: &Flver2, place: Place) -> String {
    match place {
        Place::Model => words.get("MODEL_SaveCheck_Object_Model").to_owned(),
        Place::Mesh(i) => words.format("MODEL_SaveCheck_Object_Mesh", &[&i]),
        Place::Node(i) => words.format("MODEL_SaveCheck_Object_Node", &[&i, &f.nodes[i].name]),
        Place::Dummy(i) => words.format("MODEL_SaveCheck_Object_Dummy", &[&i, &f.dummies[i].reference_id]),
        Place::Skeletons => words.get("MODEL_SaveCheck_Object_Skeleton_Set").to_owned(),
    }
}

pub(super) fn check_model(c: &ToolCall) -> ToolResult<Value> {
    let model = Target::read(c)?;
    let f = model.read_flver(c)?;
    let (des, settings, words) = c.read_at(model.file.project, |p| {
        Ok((
            sb_core::app_host::descriptor(p)?.project_type == ProjectType::DES,
            p.shared.get::<Settings>(),
            p.shared.get::<Localization>(),
        ))
    })?;
    let mut findings = rules::check(&f, des);
    findings.sort_by_key(|f| f.severity);
    let count = |severity| findings.iter().filter(|f| f.severity == severity).count();
    let errors = count(Severity::Error);
    let warnings = count(Severity::Warning);
    let settings = &settings.model_editor;
    let stop = settings.ModelEditor_SaveCheck_Enabled
        && (errors > 0 || warnings > 0 && settings.ModelEditor_SaveCheck_Stop_On_Warnings);
    let issues=findings.iter().take(200).map(|item|json!({"severity":format!("{:?}",item.severity),"kind":kind(&item.issue),"on":name(&words,&f,item.place),"text":item.issue.text(&words)})).collect::<Vec<_>>();
    Ok(
        json!({"file":model.file_name,"model":model.name,"errors":errors,"warnings":warnings,"stopsSave":stop,"issues":issues}),
    )
}
