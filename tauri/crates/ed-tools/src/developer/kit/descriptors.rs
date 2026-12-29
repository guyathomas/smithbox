//! Find reachable material descriptors in collision archives. Follow shared
//! objects once and inspect records stored inline in arrays as well.
use super::{assets::pair, Report, Source};
use sb_containers::unwrap_dcx;
use sb_contract::{AppError, Result, TaskContext};
use sb_havok::{file::read_compendium, HavokDocument, HavokProfile, Items, ObjectGraph, ObjectId, Record, Value};
use sb_project::vfs::VfsPath;
use std::{collections::HashSet, fmt::Write, sync::Arc};

pub(super) fn find(cx: &TaskContext, source: &Source) -> Result<Report> {
    let profile = HavokProfile::from_game(source.target()).ok_or_else(|| AppError::unsupported(source.target()))?;
    let files = source
        .dictionary
        .entries
        .iter()
        .filter(|entry| entry.collision(source.game) && !entry.path.contains("60_") && !entry.path.contains("61_"))
        .collect::<Vec<_>>();
    let mut report = Report::default();
    let mut text = String::new();
    for entry in &files {
        report.checking(cx, &entry.path, files.len())?;
        let mut check = || -> Result<()> {
            let path = VfsPath::new(&entry.path)?;
            let Some(header) = source.files.try_read(&path)? else { return Ok(()) };
            let files = pair(source, &path, &header)?;
            let options = &source.options;
            let compendium = files
                .iter()
                .find(|file| file.name.as_deref().is_some_and(|n| n.contains(".compendium")))
                .map(|file| -> Result<_> {
                    let (raw, _) = unwrap_dcx(&file.bytes, options)?;
                    Ok(Arc::new(read_compendium(&raw, profile)?))
                })
                .transpose()?;
            for file in files {
                cx.check()?;
                let Some(name) = file.name.as_deref().filter(|n| n.to_ascii_lowercase().contains(".hkx")) else {
                    continue;
                };
                let parse = || -> Result<_> {
                    let (raw, _) = unwrap_dcx(&file.bytes, options)?;
                    Ok(HavokDocument::read(&raw, profile, compendium.as_ref())?)
                };
                match parse() {
                    Ok(doc) => report.changed += inspect(name, &doc.objects, doc.root, &mut text),
                    Err(error) => report.failed(name, error),
                }
            }
            Ok(())
        };
        if let Err(error) = check() {
            cx.check()?;
            report.failed(&entry.path, error);
        }
    }
    report.clipboard = Some(text);
    Ok(report)
}

fn inspect(filename: &str, graph: &ObjectGraph, root: ObjectId, text: &mut String) -> usize {
    let mut count = 0;
    let mut seen = HashSet::new();
    let mut queue = vec![root];
    while let Some(id) = queue.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(record) = graph.get(id) else { continue };
        record.visit(&mut |r| {
            for (_, value) in r.fields() {
                collect(value, &mut queue);
            }
            if !r.ty().is_a("hknpMaterialDescriptor") {
                return;
            }
            if count == 0 {
                writeln!(text, "{filename}").unwrap();
            }
            let name = label(r);
            let material = member(graph, r, "material").and_then(|m| member(graph, m, "material")).map_or("", label);
            let id = match r.get("materialId") {
                Some(Value::UInt(n)) => n.to_string(),
                Some(Value::Int(n)) => n.to_string(),
                _ => String::new(),
            };
            writeln!(text, "--------\n{name}\n--------\n{id}\n->\n{material}").unwrap();
            count += 1;
        });
    }
    count
}

fn collect(value: &Value, queue: &mut Vec<ObjectId>) {
    match value {
        Value::Pointer(Some(id)) => queue.push(*id),
        Value::Array(array) => {
            if let Items::Values(items) = &array.items {
                for item in items {
                    collect(item, queue);
                }
            }
        }
        Value::PointedValues(items) => {
            if let Items::Values(items) = items.as_ref() {
                for item in items {
                    collect(item, queue);
                }
            }
        }
        _ => (),
    }
}

fn member<'a>(graph: &'a ObjectGraph, record: &'a Record, key: &str) -> Option<&'a Record> {
    match record.get(key)? {
        Value::Record(r) => Some(r),
        Value::Pointer(Some(id)) => graph.get(*id),
        _ => None,
    }
}

fn label(record: &Record) -> &str {
    match record.get("name") {
        Some(Value::String(Some(name))) => name,
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_descriptor_can_point_to_a_named_material_in_another_object() {
        let mut graph = ObjectGraph::new(sb_havok::profile::ER.registry());
        let mut reference = graph.new_record("hknpRefMaterial").unwrap();
        reference.record_mut("material").unwrap().set("name", Value::String(Some("Stone".into()))).unwrap();
        let id = graph.add(reference);
        let mut descriptor = graph.new_record("hknpMaterialDescriptor").unwrap();
        descriptor.set("materialId", Value::UInt(7)).unwrap();
        descriptor.set("material", Value::Pointer(Some(id))).unwrap();
        descriptor.set("name", Value::String(Some("Floor".into()))).unwrap();
        let root = graph.add(descriptor);
        graph.create("hknpMaterialDescriptor").unwrap();
        let mut text = String::new();
        assert_eq!(inspect("level.hkx", &graph, root, &mut text), 1);
        assert_eq!(text, "level.hkx\n--------\nFloor\n--------\n7\n->\nStone\n");
    }
}
