use super::*;
use actions::{RevertAnimation, RevertTimeAct};
use sb_contract::VanillaStatus;

pub(super) fn check(c: &ToolCall) -> ToolResult<Checked> {
    let requested = c.trimmed("file").map(|_| Source::open(c, "file")).transpose()?;
    c.read(|p| {
        let sources = if let Some(open) = requested {
            vec![open.get(p)?]
        } else {
            bank(p)?.all_sources().filter(|src| src.is_unsaved()).collect()
        };
        let assets = p.parts.get::<TimeActAssets>()?;
        let text = tae_data::text_of(p.shared.get::<Localization>());
        let mut result = Checked { files: Vec::new(), issues: Vec::new() };
        for source in sources {
            result.files.push(source.name.clone());
            for issue in tae_data::check_before_save(source, &assets.groups, &text) {
                let location = source.entry(issue.entry).map(|e| e.file.name.clone());
                let kind = if issue.fix.is_some() { "Fixable" } else { "Check" };
                result.issues.push(Issue {
                    severity: crate::mcp_host::IssueSeverity::Warning,
                    file: Some(source.name.clone()),
                    location,
                    kind: kind.to_owned(),
                    message: issue.message,
                });
            }
        }
        Ok(result)
    })
}

pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let src = Source::open(c, "file")?;
    c.read_at(src.project,|p|{
        let source=src.get(p)?;
        if let Some(item)=c.trimmed("item"){
            let (entry,anim)=animation(source,item)?;
            let diff=source.animation_diff(entry,anim);
            let state=diff.as_ref().map_or(VanillaStatus::None,|d|d.status);
            let events=diff.as_ref().filter(|d|d.events_changed||d.status==VanillaStatus::Added).map(|d|{
                let matches=d.events(anim,source.vanilla_animation(entry,anim));
                json!({"added":matches.added_count(),"removed":matches.removed.len(),"modified":matches.modified_count()})
            });
            return Ok(json!({"editor":"timeacts","file":source.name,"item":source.animation_name(entry,anim),
                "timeAct":entry.file.name,"status":status(state),"events":events,
                "headerChanged":diff.as_ref().is_some_and(|d|d.mini_header_changed).then_some(true),
                "fileNameChanged":diff.as_ref().is_some_and(|d|d.file_name_changed).then_some(true),
                "groupsChanged":diff.as_ref().is_some_and(|d|d.groups_changed).then_some(true)}));
        }
        let vanilla=source.open().and_then(|s|s.vanilla());
        let limit=c.limit("limit",1000);
        let mut changed=Vec::new();
        for entry in source.entries(){
            let diff=source.entry_diff(entry,true);
            let state=diff.as_ref().map_or(VanillaStatus::None,|d|d.status);
            if state==VanillaStatus::Unchanged{continue;}
            let game=vanilla.and_then(|src|src.entry(entry)).and_then(|e|e.time_act());
            let removed:Vec<_>=diff.iter().flat_map(|d|d.removed_animations.iter()).take(limit).filter_map(|i|Some(game?.data.animations.get(*i)?.id)).collect();
            changed.push(json!({"timeAct":entry.file.name,"status":status(state),
                "headerChanged":diff.as_ref().is_some_and(|d|d.header_changed).then_some(true),
                "addedAnimations":diff.as_ref().map_or(0,|d|d.added_animations),
                "modifiedAnimations":diff.as_ref().map_or(0,|d|d.modified_animations),
                "removedAnimations":removed}));
        }
        let note=changed.is_empty().then_some("No time act differs from the game's.");
        Ok(json!({"editor":"timeacts","file":source.name,"gameHasSource":vanilla.is_some_and(|v|v.is_there),"changedTimeActs":changed,"message":note}))
    })
}

pub(super) fn revert(c: &ToolCall) -> ToolResult<Value> {
    change(c, "file", |p, src, view| {
        let source = src.get(p)?;
        let history = tae_edit::history(view);
        if let Some(name) = c.trimmed("timeAct") {
            let entry = source.entries().iter().find(|e| e.file.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
                ToolError::new(format!("{} has no time act '{name}'. compare_vanilla lists them.", source.name))
            })?;
            let step = RevertTimeAct::new(p, view, entry.uid).map_err(refused)?.ok_or_else(|| {
                ToolError::new(format!(
                    "{} can't be reverted now: the game has no copy or the time act is unchanged.",
                    entry.file.name
                ))
            })?;
            let reply = json!({"reverted":true,"file":source.name,"timeAct":entry.file.name});
            p.execute(history, Box::new(step)).map_err(refused)?;
            return Ok(reply);
        }
        let item = c
            .trimmed("item")
            .ok_or_else(|| ToolError::new("Give 'item' (an animation) or 'timeAct' (a whole time act)."))?;
        let (entry, anim) = animation(source, item)?;
        let step = RevertAnimation::new(p, view, anim.uid).map_err(refused)?.ok_or_else(|| {
            ToolError::new(format!("{item} can't be reverted now: the game has no such animation or it is unchanged."))
        })?;
        let reply = json!({"reverted":true,"file":source.name,"item":source.animation_name(entry,anim)});
        p.execute(history, Box::new(step)).map_err(refused)?;
        Ok(reply)
    })
}
