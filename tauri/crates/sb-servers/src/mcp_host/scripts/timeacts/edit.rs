use super::*;
use actions::{AddEvents, DeleteEvents, EditEvents, EventChange, EventEdit, NewEvent};
use sb_contract::Description;
use sb_io::Vector2;
use std::collections::BTreeSet;

fn parse(old: &ParamValue, name: &str, input: &str) -> ToolResult<ParamValue> {
    use ParamValue::*;
    let s = input.trim();
    let bad = |ty: &str| ToolError::new(format!("'{input}' is not a valid {ty} value for {name}."));
    let n = match old {
        B(_) => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => B(true),
            "false" | "0" => B(false),
            _ => return Err(bad("Boolean")),
        },
        U8(_) => U8(s.parse().map_err(|_| bad("Byte"))?),
        S8(_) => S8(s.parse().map_err(|_| bad("SByte"))?),
        U16(_) => U16(s.parse().map_err(|_| bad("UInt16"))?),
        S16(_) => S16(s.parse().map_err(|_| bad("Int16"))?),
        U32(_) => U32(s.parse().map_err(|_| bad("UInt32"))?),
        S32(_) => S32(s.parse().map_err(|_| bad("Int32"))?),
        U64(_) => U64(s.parse().map_err(|_| bad("UInt64"))?),
        S64(_) => S64(s.parse().map_err(|_| bad("Int64"))?),
        F32(_) => F32(s.parse::<f32>().ok().filter(|f| f.is_finite()).ok_or_else(|| bad("Single"))?),
        F64(_) => F64(s.parse::<f64>().ok().filter(|f| f.is_finite()).ok_or_else(|| bad("Double"))?),
        F32Grad(_) => {
            let [x, y] = components(s).ok_or_else(|| bad("Vector2"))?;
            F32Grad(Vector2 { x, y })
        }
        Aob(_) => return Err(ToolError::new(format!("{name} can't be set here."))),
    };
    Ok(n)
}

fn time(c: &ToolCall, field: &str) -> ToolResult<Option<f32>> {
    c.number(field)
        .map(|n| {
            let t = n as f32;
            t.is_finite()
                .then_some(t)
                .ok_or_else(|| ToolError::new(format!("{field} must be a finite number of seconds.")))
        })
        .transpose()
}

pub(super) fn set_time_act_event(c: &ToolCall) -> ToolResult<Value> {
    change(c, "source", |p, src, view| {
        let source = src.get(p)?;
        let (entry, anim) = animation(source, c.text("animation"))?;
        let index = c.integer("eventIndex") as usize;
        let ev = anim.events.get(index).ok_or_else(|| {
            ToolError::new(format!(
                "The animation has {} events; eventIndex must be 0 to {}.",
                anim.events.len(),
                anim.events.len() as i64 - 1
            ))
        })?;
        let (start, end) = (time(c, "start")?, time(c, "end")?);
        let params = c.value("params").as_object().filter(|p| !p.is_empty());
        if start.is_none() && end.is_none() && params.is_none() {
            return Err(ToolError::new("Nothing to change: pass params, start and/or end."));
        }
        let data = &ev.data;
        let mut edits = Vec::new();
        let mut changes = Vec::new();
        if start.is_some() || end.is_some() {
            let (start, end) = (start.unwrap_or(data.start_time), end.unwrap_or(data.end_time));
            if end < start {
                return Err(ToolError::new(format!("The end ({end}) is before the start ({start}).")));
            }
            if start != data.start_time || end != data.end_time {
                let times = |a, b| format!("{} - {}", sb_params::format_f32(a), sb_params::format_f32(b));
                changes.push(json!({"field":"time","from":times(data.start_time,data.end_time),"to":times(start,end)}));
                edits.push(EventEdit { event: ev.uid, change: EventChange::Times { start, end } });
            }
        }
        if let Some(params) = params {
            let big = entry.big_endian();
            let def = p.parts.get::<TimeActAssets>()?.def(&source.name);
            let (def, values) = def.and_then(|d| d.parameters(data, big).map(|(_, v)| (d, v))).ok_or_else(|| {
                ToolError::new(format!(
                    "Event {index} (type {}) has no template that fits it, so its parameters can't be edited.",
                    data.event_type
                ))
            })?;
            let mut supplied = std::collections::HashSet::new();
            for (key, raw) in params {
                let (name, old) = values
                    .get_key_value(key.trim())
                    .or_else(|| values.iter().find(|(n, _)| n.eq_ignore_ascii_case(key.trim())))
                    .ok_or_else(|| {
                        let names = values.keys().cloned().collect::<Vec<_>>().join(", ");
                        ToolError::new(format!("Event {index} has no parameter '{key}'. Parameters: {names}."))
                    })?;
                if !supplied.insert(name) {
                    return Err(ToolError::new(format!("{name} was supplied twice.")));
                }
                let value = parse(old, name, raw.as_str().unwrap_or_default())?;
                if tae_edit::same_value(&value, old) {
                    continue;
                }
                changes.push(json!({"field":name,"from":text(old),"to":text(&value)}));
                let change = EventChange::parameter(def, data, big, name, value)
                    .ok_or_else(|| ToolError::new(format!("{name} can't be set here.")))?;
                edits.push(EventEdit { event: ev.uid, change });
            }
        }
        if edits.is_empty() {
            return Ok(json!({"changed":0,"message":"The event already has these values."}));
        }
        let reply = json!({"source":source.name,"animation":source.animation_name(entry,anim),"eventIndex":index,"changed":changes.len(),"changes":changes});
        let step = EditEvents::new(p, view, edits, Description::new("Edit time act event"))?
            .ok_or_else(|| ToolError::new("The event was not changed."))?;
        p.execute(tae_edit::history(view), Box::new(step)).map_err(refused)?;
        Ok(reply)
    })
}

fn event_type<'a>(def: Option<&'a Arc<TimeActDef>>, given: &str) -> ToolResult<&'a tae::EventTemplate> {
    let template = def
        .and_then(|d| d.template())
        .ok_or_else(|| ToolError::new("This game has no time act templates, so events can't be built."))?;
    let name = given.trim();
    if name.is_empty() {
        return Err(ToolError::new("An event type is required."));
    }
    if let Ok(id) = name.parse::<i32>() {
        return template
            .events
            .get(&id)
            .ok_or_else(|| ToolError::new(format!("This game's templates have no event type {id}.")));
    }
    template
        .events
        .values()
        .find(|t| t.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| ToolError::new(format!("This game's templates have no event type '{name}'.")))
}

pub(super) fn add_time_act_event(c: &ToolCall) -> ToolResult<Value> {
    change(c, "source", |p, src, view| {
        let source = src.get(p)?;
        let (entry, anim) = animation(source, c.text("animation"))?;
        if matches!(anim.data.mini_header, tae::AnimMiniHeader::ImportOtherAnim { .. }) {
            return Err(ToolError::new("This animation uses another animation's events; add them there."));
        }
        let template = event_type(p.parts.get::<TimeActAssets>()?.def(&source.name), c.text("type"))?;
        let start = time(c, "start")?.ok_or_else(|| ToolError::new("start is required."))?;
        let end = time(c, "end")?.unwrap_or(start + 10. / 30.);
        if start < 0. || end < start {
            return Err(ToolError::new("start must be 0 or more, and end at or after start."));
        }
        let unk04 = anim.events.iter().find(|e| e.data.event_type == template.id).map_or(0, |e| e.data.unk04);
        let bytes = template.default_bytes(entry.big_endian()).map_err(|e| ToolError::new(e.to_string()))?;
        let event = tae::Event::new(start, end, template.id, unk04, bytes);
        let mut reply = json!({"source":source.name,"animation":anim.data.id,"type":template.id,"name":template.name,"start":number(start),"end":number(end)});
        let failed = || ToolError::new("Smithbox did not add the event. Check the Smithbox log.");
        let step = AddEvents::new(p, view, vec![NewEvent { animation: anim.uid, event }])?.ok_or_else(failed)?;
        let uid = step.events().first().copied().ok_or_else(failed)?;
        p.execute(tae_edit::history(view), Box::new(step)).map_err(refused)?;
        reply["eventIndex"] = bank(p)?.find_event(uid)?.2.event_index(uid).ok_or_else(failed)?.into();
        Ok(reply)
    })
}

pub(super) fn delete_time_act_events(c: &ToolCall) -> ToolResult<Value> {
    change(c, "source", |p, src, view| {
        let source = src.get(p)?;
        let (_, anim) = animation(source, c.text("animation"))?;
        let indices = c
            .value("eventIndices")
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| ToolError::new("No event indices given."))?;
        let len = anim.events.len();
        let mut good = BTreeSet::new();
        let mut bad = Vec::new();
        for n in indices {
            if let Some(i) = n.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < len) {
                good.insert(i);
            } else {
                bad.push(n.to_string());
            }
        }
        if !bad.is_empty() {
            return Err(ToolError::new(format!(
                "The animation has {len} events; {} is not an index. Nothing was deleted.",
                bad.join(", ")
            )));
        }
        let mut removed = Vec::new();
        let mut ids = Vec::new();
        for i in good {
            let event = &anim.events[i];
            let e = &event.data;
            ids.push(event.uid);
            removed.push(json!({"type":e.event_type,"start":number(e.start_time),"end":number(e.end_time)}));
        }
        let reply = json!({"source":source.name,"animation":anim.data.id,"deleted":removed,"left":len-ids.len()});
        let step = DeleteEvents::new(p, view, &ids)?.ok_or_else(|| ToolError::new("No events were deleted."))?;
        p.execute(tae_edit::history(view), Box::new(step)).map_err(refused)?;
        Ok(reply)
    })
}
