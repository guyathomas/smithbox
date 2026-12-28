use super::*;

pub(super) fn list_time_act_sources(c: &ToolCall) -> ToolResult<Value> {
    let kind = match c.text("list").trim().to_ascii_lowercase().as_str() {
        "" | "all" => None,
        "character" | "characters" => Some(SourceKind::Character),
        "asset" | "assets" => Some(SourceKind::Asset),
        "behavior" | "behaviors" | "behaviour" => Some(SourceKind::Behavior),
        _ => return Err(ToolError::new("list must be 'character', 'asset' or 'behavior'.")),
    };
    let filter = c.text("filter").trim().to_lowercase();
    let offset = c.integer("offset").max(0) as usize;
    c.read(|p| {
        let bank = bank(p)?;
        let sources: Vec<_> = bank
            .all_sources()
            .filter(|s| kind.is_none_or(|k| k == s.rules.kind) && s.name.to_lowercase().contains(&filter))
            .collect();
        let total = sources.len();
        let page: Vec<_> = sources
            .into_iter()
            .skip(offset)
            .take(c.limit("limit", 1000))
            .map(|s| {
                json!({
                    "name":s.name,"list":s.rules.kind,"path":s.path.as_str(),"modified":s.is_unsaved().then_some(true)
                })
            })
            .collect();
        Ok(json!({"scanning":bank.is_scanning().then_some(true),"total":total,"offset":offset,"sources":page}))
    })
}

pub(super) fn list_time_act_animations(c: &ToolCall) -> ToolResult<Value> {
    let src = Source::open(c, "source")?;
    let filter = c.text("filter").trim().to_lowercase();
    let ty = c.given_integer("eventType");
    let offset = c.integer("offset").max(0) as usize;
    c.read_at(src.project,|p|{
        let source=src.get(p)?;
        let mut total=0;
        let mut failed=Vec::new();
        let mut page=Vec::new();
        for entry in source.entries(){
            let Some(tae)=&entry.time_act else{failed.push(&entry.file.name);continue};
            for anim in &tae.animations{
                let name=source.animation_name(entry,anim);
                if !name.to_lowercase().contains(&filter)||ty.is_some_and(|ty|!anim.events.iter().any(|e|e.data.event_type==ty)){continue;}
                if total>=offset&&page.len()<c.limit("limit",1000){
                    page.push(json!({"name":name,"timeAct":entry.file.name,"events":anim.events.len()}));
                }
                total+=1;
            }
        }
        Ok(json!({"source":source.name,"timeActs":source.entries().len(),"failed":(!failed.is_empty()).then_some(failed),"total":total,"offset":offset,"animations":page}))
    })
}

pub(super) fn get_time_act_animation(c: &ToolCall) -> ToolResult<Value> {
    let src = Source::open(c, "source")?;
    let ty = c.given_integer("eventType");
    c.read_at(src.project,|p|{
        let source=src.get(p)?;
        let (entry,anim)=animation(source,c.text("animation"))?;
        let mode=p.shared.get::<Settings>().time_act_editor.TimeActEditor_Field_Name_Mode;
        let def=p.parts.get::<TimeActAssets>()?.def(&source.name);
        let events:Vec<_>=anim.events.iter().enumerate().filter(|(_,ev)|ty.is_none_or(|ty|ty==ev.data.event_type)).map(|(index,ev)|{
            let data=&ev.data;
            let typed=def.and_then(|def|def.parameters(data,entry.big_endian()).map(|(template,values)|(def,template,values)));
            let name=typed.as_ref().map(|(_,t,_)|&t.name).filter(|n|!n.trim().is_empty());
            let params=typed.as_ref().map(|(def,_,values)|values.iter().map(|(key,v)|{
                let display=def.display_name(data.event_type,key,mode);
                let label=(!display.trim().is_empty()&&display!=key).then_some(display);
                (key.clone(),json!({"value":text(v),"label":label}))
            }).collect::<serde_json::Map<_,_>>());
            json!({"index":index,"type":data.event_type,"typeName":name,"start":number(data.start_time),"end":number(data.end_time),"params":params})
        }).collect();
        Ok(json!({"source":source.name,"animation":source.animation_name(entry,anim),"timeAct":entry.file.name,"modified":entry.is_unsaved().then_some(true),"events":events}))
    })
}

pub(super) fn select_time_act_animation(c: &ToolCall) -> ToolResult<Value> {
    let src = Source::open(c, "source")?;
    c.navigate(|p| {
        let source = src.get(p)?;
        let (entry, anim) = animation(source, c.text("animation"))?;
        let selected = format!("{} / {}", source.name, source.animation_name(entry, anim));
        let (entry, anim) = (entry.uid, anim.uid);
        let shown = TimeActViews::select_source(p, view(p)?, src.uid)?;
        TimeActViews::select_time_act(p, shown, Some(entry))?;
        TimeActViews::select_animation(p, shown, Some(anim))?;
        Ok(json!({"selected":selected,"note":"Shown in the Time Act Editor."}))
    })
}
