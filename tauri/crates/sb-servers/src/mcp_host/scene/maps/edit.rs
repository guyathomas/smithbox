use super::*;
use actions::{DuplicateOptions, IdOptions};
use sb_fields::{Access, FieldType, Step};
use sb_maps::{query_core::Random, read::MapFile};
use session::{EntityData, NewValue};

fn target<'a>(p: &'a Project, c: &ToolCall) -> ToolResult<&'a OpenMap> {
    let map = loaded(p, c.text("map"))?;
    editable(p, map.view())?;
    Ok(map)
}

pub(super) fn set_map_entity_fields(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let map = target(p, c)?;
        let found = entity(map, c.text("name"), c.text("kind"))?;
        let prepared = fields::prepare(found.entry, c.value("values"), "field")?;
        let (doc, id) = (map.id(), found.id);
        let (changes, values): (Vec<_>, Vec<_>) = prepared
            .into_iter()
            .map(|update| (update.change, NewValue { object: id, path: update.path, value: update.new }))
            .unzip();
        if values.is_empty() {
            return Ok(json!({"changed":0,"message":"All fields already had these values."}));
        }
        let step = actions::set_fields(p, values)
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("The editor refused these field changes."))?;
        step.run(p).map_err(refused)?;
        let map = session(p)?.map(doc)?;
        Ok(json!({"map":map.name(),"name":map.name_of(id),"changed":changes.len(),"changes":changes}))
    })
}

pub(super) fn duplicate_map_entity(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let map = target(p, c)?;
        let found = entity(map, c.text("name"), c.text("kind"))?;
        let (doc, id, label) = (map.id(), found.id, found.label);
        let options = DuplicateOptions {
            ids: IdOptions { unique_instance_ids: true, clear_entity_ids: true, ..Default::default() },
            ..Default::default()
        };
        let edits = actions::duplicate(p, &[id], &options, &mut Random::new())
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("The Map Editor could not duplicate this object."))?;
        edits.step.run(p).map_err(refused)?;
        let map = session(p)?.map(doc)?;
        let copies =
            edits.pairs.into_iter().filter(|(from, _)| *from == id).map(|(_, to)| map.name_of(to)).collect::<Vec<_>>();
        Ok(json!({"map":map.name(),"kind":label,"source":map.name_of(id),"copies":copies}))
    })
}

pub(super) fn list_map_entity_types(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        view(p)?;
        // No map has to be open to see the current game's entry classes.
        let file = MapFile::new(sb_core::app_host::descriptor(p)?.project_type).map_err(refused)?;
        let names = |param: &dyn sb_msb::MsbParam| {
            let mut list = param.kinds().iter().map(|k| k.name).collect::<Vec<_>>();
            list.sort_unstable();
            list
        };
        Ok(json!({"parts":names(file.parts()),"regions":names(file.regions()),"events":names(file.events())}))
    })
}

fn class(map: &OpenMap, ty: &str, kind: &str) -> ToolResult<(EntityKind, &'static str, &'static str)> {
    let ty = ty.trim();
    if ty.is_empty() {
        return Err(ToolError::new("A type is required. Use list_map_entity_types to see them."));
    }
    if kind.trim().eq_ignore_ascii_case("all") {
        return Err(ToolError::new("kind must be 'parts', 'regions' or 'events'."));
    }
    let mut found = None;
    for (kind, label) in kinds(kind)? {
        if let Some(name) = actions::classes(map, kind).into_iter().find(|name| name.eq_ignore_ascii_case(ty)) {
            if found.is_some() {
                return Err(ToolError::new(format!("'{ty}' is a type of more than one kind. Pass kind.")));
            }
            found = Some((kind, label, name));
        }
    }
    found.ok_or_else(|| {
        ToolError::new(format!("'{ty}' is not a type this game can create in that kind. Use list_map_entity_types."))
    })
}

pub(super) fn create_map_entity(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let map = target(p, c)?;
        let doc = map.id();
        let (kind, label, name) = class(map, c.text("type"), c.text("kind"))?;
        let object = actions::new_object(map, kind, name).map_err(refused)?;
        let mut values = Vec::new();
        let key = |field: &str| FieldPath::from(vec![Step::Field(field.to_owned())]);
        if let Some(model) = c.given("model") {
            if kind != EntityKind::Part {
                return Err(ToolError::new("Only parts have a model."));
            }
            values.push((key("ModelName"), Plain::String(model.trim().to_owned())));
        }
        if let Some(text) = c.trimmed("position") {
            let [x, y, z] = source::components(text)
                .filter(|v: &[f32; 3]| v.iter().all(|x| x.is_finite()))
                .ok_or_else(|| ToolError::new("Give position as three finite numbers, 'x, y, z'."))?;
            if let EntityData::Entry(entry) = &object.data {
                if entry.object_type().visible().any(|(_, d)| {
                    d.name == "Position" && d.access == Access::ReadWrite && matches!(d.ty, FieldType::Vector3)
                }) {
                    values.push((key("Position"), Plain::Vector3(sb_io::Vector3::new(x, y, z))));
                }
            }
        }
        let added = actions::create(p, doc, object, values, None, None)
            .map_err(refused)?
            .ok_or_else(|| ToolError::new(format!("A {name} can't be created in {}.", map.name())))?;
        let &object = added.objects.first().ok_or_else(|| ToolError::new("No object was created."))?;
        added.step.without_selection().run(p).map_err(refused)?;
        let map = session(p)?.map(doc)?;
        Ok(
            json!({"map":map.name(),"kind":format!("{label}s"),"type":name,"name":map.name_of(object),"model":model(map,object)}),
        )
    })
}

pub(super) fn delete_map_entities(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let map = target(p, c)?;
        let names =
            c.value("names").as_array().filter(|a| !a.is_empty()).ok_or_else(|| ToolError::new("No names given."))?;
        let mut seen = HashSet::new();
        let mut objects = Vec::new();
        let mut deleted = Vec::new();
        for name in names {
            let found = entity(map, name.as_str().unwrap_or_default(), c.text("kind"))?;
            if seen.insert(found.id) {
                objects.push(found.id);
                deleted.push(found.entry.name());
            }
        }
        let broken = actions::broken_by_deleting(session(p)?, &objects).map_err(refused)?;
        let references = broken
            .iter()
            .map(|r| {
                let field = r
                    .path
                    .steps()
                    .iter()
                    .rev()
                    .find_map(|s| match s {
                        Step::Field(name) => Some(name.as_str()),
                        _ => None,
                    })
                    .unwrap_or_default();
                format!("{}.{field}", map.name_of(r.object))
            })
            .collect::<Vec<_>>();
        if !broken.is_empty() && c.flag("clearReferences") != Some(true) {
            let message = broken
                .iter()
                .zip(&references)
                .take(20)
                .map(|(r, field)| format!("{field} → {}", map.name_of(r.target)))
                .collect::<Vec<_>>()
                .join("; ");
            let extra = if broken.len() > 20 { format!(" (and {} more)", broken.len() - 20) } else { String::new() };
            return Err(ToolError::new(format!("Other objects refer to these, so nothing was deleted: {message}{extra}. Pass clearReferences: true to empty them, or change them first.")));
        }
        let result = json!({"map":map.name(),"deleted":deleted,"clearedReferences":references});
        let step = actions::delete(p, &objects, true)
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("The Map Editor could not delete these objects."))?;
        step.run(p).map_err(refused)?;
        Ok(result)
    })
}

pub(super) fn change_map_entity_type(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let map = target(p, c)?;
        let found = entity(map, c.text("name"), c.text("kind"))?;
        let (_, _, to) = class(map, c.text("type"), found.label)?;
        let from = found.entry.kind().name;
        if from == to {
            return Ok(json!({"changed":false,"message":format!("{} is already a {from}.",found.entry.name())}));
        }
        let result = json!({"changed":true,"map":map.name(),"name":found.entry.name(),"from":from,"to":to});
        let step = actions::change_class(p, &[found.id], &[(from, to)])
            .map_err(refused)?
            .ok_or_else(|| ToolError::new(format!("A {from} can't become a {to}.")))?;
        step.run(p).map_err(refused)?;
        Ok(result)
    })
}
