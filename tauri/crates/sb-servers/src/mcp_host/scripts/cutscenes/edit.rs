use super::*;
use parameters::update;

/// Mutate a private copy. A bad parameter anywhere cancels the entire
/// request, including a rename or timing change that came before it.
fn edit(
    c: &ToolCall,
    title: &str,
    run: impl FnOnce(&Project, &File, &mut Content, &Meta) -> ToolResult<Value>,
) -> ToolResult<Value> {
    c.require_edits()?;
    let file = File::open(c)?;
    change_at(c, file.project, |p| {
        file.scene(p)?;
        let view = view(p)?;
        let before = bank::snapshot(p, file.doc).map_err(refused)?;
        let mut data = (*before).clone();
        let result = run(p, &file, &mut data, &bank(p)?.meta)?;
        bank::commit(p, view, file.doc, title, before, data).map_err(refused)?;
        Ok(result)
    })
}

fn empty(value: &Value) -> bool {
    value.as_object().is_none_or(|fields| fields.is_empty())
}

pub(super) fn set_cutscene_event(c: &ToolCall) -> ToolResult<Value> {
    edit(c, "CUTSCENE_Properties_Event", |_, file, data, meta| {
        let place = file.cut(c, data)?;
        let id = c.integer("eventId");
        let (line, found) = event(&data.cuts[place], id)?;
        let uid = found.id;
        let timeline = data.cuts[place].timelines[line].id;
        let start = c.given_integer("start");
        let duration = c.given_integer("duration");
        if start.is_none() && duration.is_none() && empty(c.value("params")) && empty(c.value("timelineParams")) {
            return Err(ToolError::new("Nothing to change: pass start, duration, params and/or timelineParams."));
        }
        let mut changes = Vec::new();
        let e = &mut data.event_mut(uid).expect("located event").data;
        if let Some(start) = start.filter(|v| *v != e.start_frame) {
            if start < 0 {
                return Err(ToolError::new("start can't be negative."));
            }
            changes.push(json!({"field":"start","from":e.start_frame,"to":start}));
            e.start_frame = start;
        }
        if let Some(duration) = duration.filter(|v| *v != e.duration) {
            if duration < 1 {
                return Err(ToolError::new("duration must be at least 1."));
            }
            changes.push(json!({"field":"duration","from":e.duration,"to":duration}));
            events::set_duration(e, duration);
        }
        if !changes.is_empty() && e.start_frame.checked_add(e.duration).is_none() {
            return Err(ToolError::new("The end of the event is outside the range of a frame number."));
        }
        update(meta, &mut e.parameters, c.value("params"), "", &mut changes)?;
        let timeline = data.timeline_mut(timeline).expect("located timeline");
        update(meta, &mut timeline.parameters, c.value("timelineParams"), "timeline.", &mut changes)?;
        if changes.is_empty() {
            return Ok(json!({"changed":false,"message":"The event already has these values."}));
        }
        Ok(json!({"name":file.name,"id":id,"changed":changes.len(),"changes":changes}))
    })
}

pub(super) fn set_cutscene_resource(c: &ToolCall) -> ToolResult<Value> {
    edit(c, "CUTSCENE_Properties_Resource", |p, file, data, meta| {
        let key = c.trimmed("resource").ok_or_else(|| ToolError::new("A resource (index or name) is required."))?;
        let index = locate(key, data.resources.iter().map(|r| r.data.name.as_str())).ok_or_else(|| {
            ToolError::new(format!("The file has no resource '{key}'. Use get_cutscene to see them."))
        })?;
        let name = c.given("name");
        if name.is_none() && empty(c.value("params")) {
            return Err(ToolError::new("Nothing to change: pass params and/or name."));
        }
        let mut changes = Vec::new();
        let original = &data.resources[index];
        if let Some(name) = name.filter(|v| *v != original.data.name) {
            if !resource_types::can_template(original.kind()) {
                return Err(ToolError::new(format!("A {} resource can't be renamed.", type_name(p, original.kind()))));
            }
            if name.trim().is_empty() || name.encode_utf16().count() > 31 || name.contains('\0') {
                return Err(ToolError::new("A resource name must be 1 to 31 characters."));
            }
            if data.resources.iter().any(|r| r.data.name == name) {
                return Err(ToolError::new(format!("The file already has a resource named {name}.")));
            }
            changes.push(json!({"field":"name","from":original.data.name,"to":name}));
            Arc::make_mut(&mut data.resources[index]).data.name = name.to_owned();
        }
        let r = &mut Arc::make_mut(&mut data.resources[index]).data;
        update(meta, &mut r.parameters, c.value("params"), "", &mut changes)?;
        if changes.is_empty() {
            return Ok(json!({"changed":false,"message":"The resource already has these values."}));
        }
        Ok(json!({"name":file.name,"resource":r.name,"changed":changes.len(),"changes":changes}))
    })
}

pub(super) fn duplicate_cutscene_event(c: &ToolCall) -> ToolResult<Value> {
    let copy = c.flag("newResource").unwrap_or(false);
    let title = if copy { "CUTSCENE_Timeline_Duplicate_New_Resource" } else { "CUTSCENE_Timeline_Duplicate" };
    edit(c, title, |p, file, data, _| {
        let place = file.cut(c, data)?;
        let id = c.integer("eventId");
        let (_, e) = event(&data.cuts[place], id)?;
        // The editor can't create a per-cut animation or camera by copying its MQB record.
        if copy && !data.resource_of(e).is_some_and(|r| resource_types::can_template(r.kind())) {
            return Err(ToolError::new("A resource of this type can't be copied"));
        }
        let uid = e.id;
        let next = data.next_event_number();
        if data.cuts.iter().any(|cut| cut.events().any(|e| e.data.id == next)) {
            return Err(ToolError::new("The cutscene has no available event number."));
        }
        let new = events::duplicate_event(data, uid, copy, &mut || p.new_id()).map_err(refused)?;
        let made = data.cuts[place].event(new).expect("created event");
        Ok(json!({"name":file.name,"copiedFrom":id,"id":made.data.id,"resource":resource_name(data,made)}))
    })
}

pub(super) fn delete_cutscene_event(c: &ToolCall) -> ToolResult<Value> {
    edit(c, "CUTSCENE_Timeline_Delete", |_, file, data, _| {
        let place = file.cut(c, data)?;
        let id = c.integer("eventId");
        let (_, e) = event(&data.cuts[place], id)?;
        let resource = resource_name(data, e).to_owned();
        let uid = e.id;
        events::delete_event(data, uid).map_err(refused)?;
        Ok(json!({"name":file.name,"deleted":id,"resource":resource}))
    })
}
