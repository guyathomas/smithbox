//! Results as text, the same as the generator's `Dump`.

use sb_fbx::{
    root_motion_candidates, FbxDocument, FbxExportResult, FbxImportedTake, FbxNode, FbxProperty, FbxScene, FbxValue,
};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use std::fmt::Write;

pub fn document(doc: &FbxDocument) -> String {
    let id = doc.footer_id.map_or("none".to_owned(), |id| hex(&id));
    let (version, binary, unusual) = (doc.version, boolean(doc.is_binary), doc.unusual_end_markers);
    let mut s = format!("version {version} binary {binary} unusual {unusual} footer {id}\n");
    for node in &doc.nodes {
        write_node(&mut s, node, 0);
    }
    s
}

fn boolean(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn write_node(s: &mut String, node: &FbxNode, depth: usize) {
    let indent = " ".repeat(depth.min(20));
    *s += &indent;
    *s += &quote(&node.name);
    if node.empty_body {
        *s += " {}";
    }
    for value in &node.properties {
        *s += " ";
        *s += &property(value);
    }
    *s += "\n";
    for child in &node.children {
        write_node(s, child, depth + 1);
    }
    if !node.children.is_empty() {
        *s += &indent;
        *s += "}\n";
    }
}

fn property(p: &FbxProperty) -> String {
    let mark = match p.compressed {
        _ if !p.is_array() => "",
        Some(true) => "+",
        Some(false) => "-",
        None => "?",
    };
    let value = match &p.value {
        FbxValue::Bool(v) => v.to_string(),
        FbxValue::Int16(v) => v.to_string(),
        FbxValue::Int32(v) => v.to_string(),
        FbxValue::Int64(v) => v.to_string(),
        FbxValue::Float(v) => raw(*v),
        FbxValue::Double(v) => double(*v),
        FbxValue::String(v) => quote(v),
        FbxValue::Raw(v) | FbxValue::BoolArray(v) => hex(v),
        FbxValue::Int32Array(v) => list(v, i32::to_string),
        FbxValue::Int64Array(v) => list(v, i64::to_string),
        FbxValue::FloatArray(v) => list(v, |&v| raw(v)),
        FbxValue::DoubleArray(v) => list(v, |&v| double(v)),
    };
    format!("{}{mark}:{value}", char::from(p.value.type_code()))
}

fn list<T>(values: &[T], to_text: impl Fn(&T) -> String) -> String {
    values.iter().map(to_text).collect::<Vec<_>>().join(",")
}

fn raw(v: f32) -> String {
    format!("#{:08X}", v.to_bits())
}

pub fn quote(text: &str) -> String {
    let mut s = String::from("\"");
    for unit in text.encode_utf16() {
        match char::from_u32(unit.into()) {
            Some(c @ ' '..='~') if c != '"' && c != '\\' => s.push(c),
            _ => write!(s, "\\u{unit:04X}").unwrap(),
        }
    }
    s + "\""
}

pub fn single(v: f32) -> String {
    if v.is_nan() {
        "#NaN".to_owned()
    } else {
        raw(v)
    }
}

pub fn double(v: f64) -> String {
    format!("${:016X}", v.to_bits())
}

fn singles(values: impl IntoIterator<Item = f32>) -> String {
    values.into_iter().map(single).collect::<Vec<_>>().join(" ")
}

pub fn vector(v: Vector3) -> String {
    singles([v.x, v.y, v.z])
}

pub fn quaternion(q: Quaternion) -> String {
    singles([q.x, q.y, q.z, q.w])
}

pub fn matrix(m: &Matrix4x4) -> String {
    singles(numbers(m))
}

pub fn numbers(m: &Matrix4x4) -> Vec<f32> {
    m.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]).collect()
}

pub fn scene(scene: &FbxScene) -> String {
    let mut s = String::new();
    let mut line = |text: String| {
        s += &text;
        s += "\n";
    };
    line(format!("version {} creator {} comment {}", scene.version, quote(&scene.creator), quote(&scene.comment)));
    let axes = [scene.axes.up, scene.axes.front, scene.axes.coord].map(|a| format!("{} {}", a.axis, a.sign));
    line(format!("axes {}", axes.join(" ")));
    let (unit, rate) = (double(scene.unit_scale_factor), double(scene.frame_rate));
    line(format!("unit {unit} rate {rate} {}", quote(&scene.axis_summary())));
    line(format!("canonical {}", matrix(&scene.to_canonical())));
    line(format!("other inherit types {}", scene.other_inherit_types));

    let id_of = |index: usize| *scene.models.get_index(index).unwrap().0;
    for (id, model) in &scene.models {
        let parent = model.parent.map_or("none".to_owned(), |p| id_of(p).to_string());
        let children = list(&model.children, |&c| id_of(c).to_string());
        line(format!("model {id} {} {} parent {parent} children {children}", quote(&model.name), quote(&model.kind)));
        for (name, value) in model.properties.iter() {
            let text = value.text.as_deref().map_or("none".to_owned(), quote);
            line(format!(" {} {} {} {text}", quote(name), quote(&value.kind), list(&value.numbers, |&v| double(v))));
        }
    }

    let mut binds: Vec<_> = scene.bind_pose.iter().collect();
    binds.sort_by_key(|(&id, _)| id);
    for (id, bind) in binds {
        line(format!("bind {id} {}", matrix(bind)));
    }
    for stack in &scene.stacks {
        let (id, name, others) = (stack.id, quote(&stack.name), stack.curve_nodes_on_other_layers);
        line(format!("stack {id} {name} {} {} others {others}", stack.start, stack.stop));
    }
    for name in root_motion_candidates(scene) {
        line(format!("candidate {}", quote(&name)));
    }

    for stack in std::iter::once(None).chain(scene.stacks.iter().take(2).map(Some)) {
        let times = stack.map_or(vec![0], |s| {
            vec![s.start, s.start.wrapping_add(1234567890), s.start.wrapping_add(2309307900), s.stop]
        });
        for time in times {
            for (id, world) in scene.models.keys().zip(scene.world_at(stack, time)) {
                line(format!("at {time} {id} {}", matrix(&world)));
            }
        }
    }
    s
}

pub fn take(take: &FbxImportedTake) -> String {
    let mut s = String::new();
    let mut line = |text: String| {
        s += &text;
        s += "\n";
    };
    let (source, rate) = (double(take.source_frame_rate), double(take.frame_rate));
    line(format!("take {} {source} {rate} {} {}", quote(&take.take), take.frame_count, quote(&take.comment)));
    for note in &take.notes {
        line(format!("note {}", quote(note)));
    }
    let mut animated: Vec<Vec<u16>> = take.animated.iter().map(|n| n.encode_utf16().collect()).collect();
    animated.sort();
    line(format!(
        "animated {}",
        animated.iter().map(|n| quote(&String::from_utf16_lossy(n))).collect::<Vec<_>>().join(" ")
    ));
    line(format!("rest from bind pose {}", boolean(take.rest_from_bind_pose)));
    for joint in &take.joints {
        let parent = joint.parent.map_or("none".to_owned(), |p| quote(&take.joints[p].name));
        line(format!("joint {} {parent} {}", quote(&joint.name), matrix(&joint.rest)));
    }
    if let Some(root) = &take.root_motion {
        line(format!("root motion {} {}", quote(&root.node), boolean(root.is_animated)));
        root.world.iter().for_each(|m| line(format!(" {}", matrix(m))));
    }
    for (name, frames) in &take.world {
        line(format!("world {}", quote(name)));
        frames.iter().for_each(|m| line(format!(" {}", matrix(m))));
    }
    for (name, values) in &take.floats {
        line(format!("float {} {}", quote(name), singles(values.iter().copied())));
    }
    s
}

pub fn result(r: &FbxExportResult) -> String {
    let (rate, root_motion) = (double(r.frame_rate), boolean(r.root_motion));
    format!(
        "{} {} {} {rate} {} {root_motion} {} {} {} {} {} {}",
        r.joints,
        r.animated_joints,
        r.frames,
        r.curves,
        r.takes,
        r.float_tracks,
        r.meshes,
        r.mesh_vertices,
        r.mesh_triangles,
        r.clusters
    )
}
