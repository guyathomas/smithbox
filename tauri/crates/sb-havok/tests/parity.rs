//! Compares with fixtures written by the C# library (tauri/parity, HavokFixtures).

mod filler;

use filler::{hash, Filler, PACKFILE_CHARACTERS, TAGFILE_CHARACTERS};
use sb_havok::packfile::{self, PackfileSource, TypesSection};
use sb_havok::reflection::{ArrayShape, HavokLayout, HavokLayoutRules, TemplateValue, Type, TypeKind};
use sb_havok::tagfile;
use sb_havok::{
    file, profile, HavokCompendium, HavokDocument, HavokFileInfo, HavokProfile, HavokSdk, HavokSource, Items,
    ObjectGraph, ObjectId, Record, TagfileDialect, Value,
};
use serde_json::Value as Json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

const PACKFILE_GAMES: [(&str, &HavokProfile); 6] = [
    ("des", &profile::DES),
    ("des_51", &profile::DES_51),
    ("ds1", &profile::DS1),
    ("ds2", &profile::DS2),
    ("ds3", &profile::DS3),
    ("bb", &profile::BB),
];

const TAGFILE_GAMES: [(&str, &HavokProfile); 6] = [
    ("ds1r", &profile::DS1R),
    ("sdt", &profile::SDT),
    ("er", &profile::ER),
    ("nr", &profile::NR),
    ("db_nt", &profile::DB_NT),
    ("ac6", &profile::AC6),
];

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn json(name: &str) -> Json {
    serde_json::from_slice(&fixture(name)).unwrap()
}

fn strings(json: &Json) -> Vec<String> {
    json.as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
}

fn assert_same_file(name: &str, actual: &[u8], expected: &[u8]) {
    if let Some(i) = (0..actual.len().max(expected.len())).find(|&i| actual.get(i) != expected.get(i)) {
        panic!(
            "{name} differs at 0x{i:X}: {:02X?} instead of {:02X?} (0x{:X} bytes instead of 0x{:X})",
            &actual[i.min(actual.len())..(i + 16).min(actual.len())],
            &expected[i.min(expected.len())..(i + 16).min(expected.len())],
            actual.len(),
            expected.len()
        );
    }
}

fn digests(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    let lines: Vec<String> = lines.into_iter().collect();
    lines.chunks(32).map(|chunk| format!("{:08X}", hash(chunk.join("\n").as_bytes()))).collect()
}

fn join(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().collect::<Vec<_>>().join(";")
}

/// Everything there is to know of a type.
fn describe(ty: Type) -> String {
    let optional = |ty: Option<Type>| ty.map(|t| t.identity.to_string()).unwrap_or_default();
    [
        ty.name.to_string(),
        ty.identity.to_string(),
        ty.size.to_string(),
        ty.alignment.to_string(),
        ty.format.to_string(),
        ty.flags.to_string(),
        ty.optionals.to_string(),
        ty.version.to_string(),
        ty.hash.map(|h| h.to_string()).unwrap_or_default(),
        optional(ty.parent()),
        optional(ty.sub_type()),
        join(ty.template_parameters.iter().map(|p| match p.value {
            TemplateValue::Type(i) => format!("{}={}", p.name, ty.resolve(i)),
            TemplateValue::Value(v) => format!("{}={v}", p.name),
        })),
        join(ty.interfaces.iter().map(|i| format!("{}@{}", ty.resolve(i.ty), i.offset))),
        join(ty.fields().iter().map(|f| format!("{}:{}:{}:{}", f.name, f.flags, f.offset, ty.field_type(f)))),
        ty.properties.len().to_string(),
        join(ty.presets.iter().map(|p| p.name.to_string())),
    ]
    .join("|")
}

#[test]
fn registries_match_csharp() {
    for (name, profile) in PACKFILE_GAMES.into_iter().chain(TAGFILE_GAMES) {
        let expected = json(&format!("registry/{name}.json"));
        let registry = profile.registry();
        assert_eq!(registry.sdk_version(), expected["SdkVersion"], "{name}");
        assert_eq!(registry.overlays(), strings(&expected["Overlays"]), "{name}");
        assert_eq!(registry.types().count() as u64, expected["Count"], "{name}");
        assert_eq!(digests(registry.types().map(describe)), strings(&expected["Types"]), "{name}");
    }
}

#[test]
fn layouts_match_csharp() {
    for (name, profile) in PACKFILE_GAMES.into_iter().chain(TAGFILE_GAMES) {
        let expected = json(&format!("registry/{name}.json"));
        let expected = expected["Layouts"].as_array().unwrap();
        assert_eq!(expected.len(), 4);
        for expected in expected {
            let rules = [HavokLayoutRules::MSVC, HavokLayoutRules::ITANIUM, HavokLayoutRules::ITANIUM_BB];
            let rules = rules.into_iter().find(|r| expected["Rules"] == r.name).unwrap();
            let infer = expected["Infer"].as_bool().unwrap();
            let mut layout = HavokLayout::new(profile.pointer_size.into(), rules, infer);
            let lines: Vec<String> = (profile.registry().types())
                .map(|ty| {
                    let l = layout.get(ty).unwrap();
                    let offsets: Vec<String> = l.member_offsets.iter().map(i32::to_string).collect();
                    let pod = if l.pod { "True" } else { "False" };
                    format!("{}|{}|{}|{pod}|{}", l.size, l.alignment, l.data_size, offsets.join(","))
                })
                .collect();
            let context = format!("{name} {} {infer}", layout.target.name);
            assert_eq!(digests(lines), strings(&expected["Types"]), "{context}");
            assert_eq!(digests(layout.notes.iter().cloned()), strings(&expected["Notes"]), "{context}");
        }
    }
}

/// The parts of a packfile that the fixtures' sources have.
fn source(version: u32, contents: &str, pointer_size: u8, big_endian: bool, order: [&str; 3]) -> PackfileSource {
    let index = |tag: &str| order.iter().position(|t| *t == tag).unwrap() as u32;
    let u32s = |values: &[u32]| -> Vec<u8> {
        values.iter().flat_map(|v| if big_endian { v.to_be_bytes() } else { v.to_le_bytes() }).collect()
    };
    let mut header = u32s(&[0x57E0E057, 0x10C0C010, 0, version]);
    header.extend([pointer_size, u8::from(!big_endian), 0, 1]);
    header.extend(u32s(&[3, index("__data__"), 0, index("__classnames__"), 0]));
    let mut version_text = contents.as_bytes().to_vec();
    version_text.push(0);
    version_text.resize(16, 0xFF);
    header.extend(version_text);
    header.extend(u32s(&[0]));
    if version < 11 {
        header.extend([0xFF; 4]);
    } else {
        header.extend(if big_endian { [0, 21, 0, 16] } else { [21, 0, 16, 0] });
        header.extend(u32s(&[20, 0, 0, 0]));
    }
    PackfileSource {
        header,
        section_header_extra: if version < 11 { Vec::new() } else { vec![0xFF; 16] },
        types: TypesSection::default(),
        pointer_size,
        big_endian,
        class_names: Vec::new(),
        data_table_lengths: [0; 3],
        section_order: order.map(str::to_owned).to_vec(),
        globals_in_member_order: false,
    }
}

const ORDER: [&str; 3] = ["__classnames__", "__types__", "__data__"];

fn source_for(profile: &HavokProfile, big_endian: bool) -> Option<PackfileSource> {
    match profile.sdk {
        HavokSdk::Hk5x if *profile == profile::DES => Some(source(5, "Havok-5.5.0-r1", 4, big_endian, ORDER)),
        HavokSdk::Hk5x => Some(source(5, "Havok-5.1.0-r1", 4, big_endian, ["__classnames__", "__data__", "__types__"])),
        HavokSdk::Hk2010 => Some(source(8, "hk_2010.2.0-r1", 4, big_endian, ORDER)),
        HavokSdk::Hk2012 => Some(source(9, "hk_2012.1.0-r1", 4, big_endian, ORDER)),
        _ if big_endian => Some(source(11, "Havok-5.5.0-r1", 8, true, ORDER)),
        _ => None,
    }
}

/// Whether two graphs hold the same values, sharing and cycles included. Objects are matched up from the roots.
fn compare_graphs(a: (&ObjectGraph, ObjectId), b: (&ObjectGraph, ObjectId)) -> Result<(), String> {
    #[derive(Default)]
    struct Matcher {
        pairs: HashMap<ObjectId, ObjectId>,
        reverse: HashMap<ObjectId, ObjectId>,
        queue: VecDeque<(ObjectId, ObjectId)>,
    }

    impl Matcher {
        fn pointers(&mut self, a: Option<ObjectId>, b: Option<ObjectId>) -> bool {
            let (Some(a), Some(b)) = (a, b) else { return a == b };
            match (self.pairs.get(&a), self.reverse.get(&b)) {
                (None, None) => {
                    self.pairs.insert(a, b);
                    self.reverse.insert(b, a);
                    self.queue.push_back((a, b));
                    true
                }
                (known, _) => known == Some(&b),
            }
        }

        fn records(&mut self, a: &Record, b: &Record) -> Result<(), String> {
            // Instantiations C# can't tell apart are read back as the first one, which only differs in its arguments
            if a.ty().name != b.ty().name || a.fields().count() != b.fields().count() {
                return Err(format!("{} is not {}", a.ty(), b.ty()));
            }
            for ((name, a_value), (b_name, b_value)) in a.fields().zip(b.fields()) {
                if name != b_name {
                    return Err(format!("{}: {name} is not {b_name}", a.ty()));
                }
                self.values(a_value, b_value).map_err(|e| format!("{}.{name}: {e}", a.ty()))?;
            }
            Ok(())
        }

        fn values(&mut self, a: &Value, b: &Value) -> Result<(), String> {
            let error = || Err(format!("{a:?} is not {b:?}"));
            match (a, b) {
                (Value::Pointer(a), Value::Pointer(b)) if self.pointers(*a, *b) => Ok(()),
                (Value::Pointer(_), _) => error(),
                (Value::Record(a), Value::Record(b)) => self.records(a, b),
                (Value::Array(a), Value::Array(b)) => match (&a.items, &b.items) {
                    (a, b) if a.len() != b.len() => error(),
                    (Items::Records(a), Items::Records(b)) => a.iter().zip(b).try_for_each(|(a, b)| self.records(a, b)),
                    (Items::Values(a), Items::Values(b)) => a.iter().zip(b).try_for_each(|(a, b)| self.values(a, b)),
                    (a, b) if a == b => Ok(()),
                    _ => error(),
                },
                (a, b) if a == b => Ok(()),
                _ => error(),
            }
        }
    }

    let mut matcher = Matcher::default();
    matcher.pointers(Some(a.1), Some(b.1));
    while let Some((left, right)) = matcher.queue.pop_front() {
        matcher.records(&a.0[left], &b.0[right])?;
    }
    Ok(())
}

/// What a file of every class is made from.
struct EveryClass {
    name: &'static str,
    classes: Vec<Type<'static>>,
    /// Three per class: one with default values and two random ones. 0 for what C# can't write.
    hashes: Vec<[u32; 3]>,
    filler: Filler,
}

impl EveryClass {
    fn new(name: &'static str, profile: &'static HavokProfile, characters: &str) -> Self {
        let registry = profile.registry();
        let unusable: HashSet<String> =
            strings(&json(&format!("classes/{name}.json"))["Unusable"]).into_iter().collect();
        let aliases = include_str!("../src/reflection/class_aliases.txt");
        let aliases = (aliases.lines())
            .skip_while(|l| *l != format!("[{}]", registry.sdk_version()))
            .skip(1)
            .take_while(|l| !l.starts_with('['))
            .map(|l| l.split('\t').next().unwrap().to_owned())
            .collect();
        let classes = registry.types().filter(|t| t.kind() == TypeKind::Record && !unusable.contains(&*t.identity));
        let hashes = fixture(&format!("classes/{name}.bin"));
        let hashes: Vec<[u32; 3]> = (hashes.as_chunks::<12>().0.iter())
            .map(|c| std::array::from_fn(|i| u32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]])))
            .collect();
        let classes: Vec<Type> = classes.collect();
        assert_eq!(classes.len(), hashes.len(), "{name}");
        Self { name, classes, hashes, filler: Filler::new(registry, characters, &unusable, &aliases) }
    }

    /// Checks each file against its hash, then reads it, which must give the same objects and the same file again.
    fn check(
        &mut self,
        write: impl Fn(&ObjectGraph, ObjectId, usize) -> sb_io::Result<Vec<u8>>,
        rewrite: impl Fn(&[u8], usize) -> sb_io::Result<(ObjectGraph, ObjectId, Vec<u8>)>,
    ) {
        let (mut wrong, mut written) = (Vec::new(), 0);
        for (ty, hashes) in self.classes.clone().into_iter().zip(self.hashes.clone()) {
            for (variant, expected) in hashes.into_iter().enumerate() {
                let (graph, root) = if variant == 0 {
                    let mut graph = ObjectGraph::new(self.filler.registry());
                    let root = graph.create(&ty.identity).unwrap();
                    (graph, root)
                } else {
                    self.filler.create(ty, variant as u64)
                };
                let context = format!("{} {ty} {variant}", self.name);
                match write(&graph, root, variant) {
                    Err(_) if expected == 0 => {}
                    Err(e) => wrong.push(format!("{context}: {e}")),
                    Ok(_) if expected == 0 && !only_writable_here(&graph) => {
                        wrong.push(format!("{context}: C# can't write this"))
                    }
                    Ok(data) if expected != 0 && hash(&data) != expected => {
                        wrong.push(format!("{context}: another file"))
                    }
                    Ok(data) => {
                        written += 1;
                        match rewrite(&data, variant) {
                            Err(e) => wrong.push(format!("{context}: can't be read: {e}")),
                            Ok((read, read_root, again)) => {
                                if let Err(e) = compare_graphs((&graph, root), (&read, read_root)) {
                                    wrong.push(format!("{context}: read differently: {e}"));
                                } else if again != data && !(expected != 0 && has_built_in_name(ty)) {
                                    wrong.push(format!("{context}: written back differently"));
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} of {} are wrong, {written} aren't:\n{}", wrong.len(), self.hashes.len() * 3, {
            wrong.truncate(25);
            wrong.join("\n")
        });
        assert!(written > self.hashes.len(), "{}: only {written} were written", self.name);
    }
}

/// Whether a graph has a type the C# library can't write but this crate can: vectors of doubles, and hkFpMath's
/// integers.
fn only_writable_here(graph: &ObjectGraph) -> bool {
    let mut found = false;
    for (_, object) in graph.iter() {
        object.visit(&mut |record| {
            found |= record.ty().fields().iter().filter(|f| f.is_serialized()).any(|f| {
                let mut ty = record.ty().field_type(f);
                while &*ty.name == "T[N]" {
                    ty = ty.inherited_sub_type().unwrap();
                }
                matches!(ty.array_shape(), ArrayShape::Fixed(_))
            });
        });
    }
    found
}

/// The header of a new packfile always gives the root's class the fifth name's offset, which is wrong for a root of the
/// four classes whose names come first. Reading such a file and writing it again puts it right.
fn has_built_in_name(ty: Type) -> bool {
    ["hkClass", "hkClassMember", "hkClassEnum", "hkClassEnumItem"].contains(&&*ty.identity)
}

#[test]
fn every_class_of_the_packfile_sdks() {
    for (name, profile) in PACKFILE_GAMES {
        let mut sources =
            [profile.big_endian, profile.big_endian, !profile.big_endian].map(|be| source_for(profile, be));
        if let (HavokSdk::Hk5x, Some(source)) = (profile.sdk, &mut sources[2]) {
            source.globals_in_member_order = true;
        }
        EveryClass::new(name, profile, PACKFILE_CHARACTERS).check(
            |graph, root, variant| packfile::write(graph, root, sources[variant].as_ref(), true),
            |data, _| {
                let file = packfile::read(data, profile.registry())?;
                let again = packfile::write(&file.objects, file.root, Some(&file.source), true)?;
                Ok((file.objects, file.root, again))
            },
        );
    }
}

fn every_class_of_a_tagfile_sdk(index: usize) {
    let (name, profile) = TAGFILE_GAMES[index];
    let registry = profile.registry();
    let dialect = TagfileDialect::for_sdk(profile.sdk).unwrap();
    // The last variant has every type in a compendium, so classes without a hash can be written too
    let compendium = HavokCompendium {
        ids: vec![1],
        sdk: profile.sdk,
        types: std::iter::once(None).chain(registry.types().map(Some)).collect(),
        top_level_types: Vec::new(),
        type_section_bytes: None,
        member_extra_values: HashMap::new(),
    };
    let compendium = |variant| (variant == 2).then_some(&compendium);
    EveryClass::new(name, profile, TAGFILE_CHARACTERS).check(
        |graph, root, variant| tagfile::write(graph, root, dialect, None, compendium(variant)),
        |data, variant| {
            let file = tagfile::read(data, registry, dialect, compendium(variant))?;
            let again = tagfile::write(&file.objects, file.root, dialect, Some(&file.source), compendium(variant))?;
            Ok((file.objects, file.root, again))
        },
    );
}

// One test each, since they take the longest
#[test]
fn every_class_of_ds1r() {
    every_class_of_a_tagfile_sdk(0);
}

#[test]
fn every_class_of_sdt() {
    every_class_of_a_tagfile_sdk(1);
}

#[test]
fn every_class_of_er() {
    every_class_of_a_tagfile_sdk(2);
}

#[test]
fn every_class_of_nr() {
    every_class_of_a_tagfile_sdk(3);
}

#[test]
fn every_class_of_db_nt() {
    every_class_of_a_tagfile_sdk(4);
}

#[test]
fn every_class_of_ac6() {
    every_class_of_a_tagfile_sdk(5);
}

/// Compares a graph with the objects C# listed, matching them up by index.
fn compare_with_json(graph: &ObjectGraph, root: ObjectId, objects: &Json) -> Result<(), String> {
    struct Matcher {
        ids: Vec<Option<ObjectId>>,
    }

    fn floats(values: &[f32], json: &Json) -> bool {
        let json: Vec<f32> = json.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
        values == json
    }

    fn components(rows: &[sb_io::Vector4]) -> Vec<f32> {
        rows.iter().flat_map(|v| [v.x, v.y, v.z, v.w]).collect()
    }

    impl Matcher {
        fn record(&mut self, record: &Record, json: &Json) -> Result<(), String> {
            if json["Type"] != record.ty().identity.as_ref() {
                return Err(format!("{} is not {}", record.ty(), json["Type"]));
            }
            let fields = json["Fields"].as_object().unwrap();
            if record.fields().map(|(name, _)| name).ne(fields.keys()) {
                return Err(format!("{} has other fields", record.ty()));
            }
            for ((name, value), json) in record.fields().zip(fields.values()) {
                if !self.value(value, json)? {
                    return Err(format!("{}.{name}: {value:?} is not {json}", record.ty()));
                }
            }
            Ok(())
        }

        fn value(&mut self, value: &Value, json: &Json) -> Result<bool, String> {
            let list = |values: Vec<Json>| json.as_array() == Some(&values);
            Ok(match value {
                Value::Bool(v) => *v == *json,
                Value::Int(v) => *v == *json,
                Value::UInt(v) => *v == *json,
                Value::Float(v) => json.as_f64().map(|f| f as f32) == Some(*v),
                Value::Double(v) => json.as_f64() == Some(*v),
                Value::String(v) => v.as_deref() == json.as_str(),
                Value::Pointer(None) => json.is_null(),
                Value::Pointer(Some(id)) => {
                    let Some(index) = json["Object"].as_u64() else { return Ok(false) };
                    *self.ids[index as usize].get_or_insert(*id) == *id
                }
                Value::Vector4(v) => floats(&[v.x, v.y, v.z, v.w], json),
                Value::Quaternion(q) => floats(&[q.x, q.y, q.z, q.w], json),
                Value::Matrix3(rows) => floats(&components(&**rows), json),
                Value::Matrix4(rows) => floats(&components(&**rows), json),
                Value::Record(record) => self.record(record, json).map(|()| true)?,
                Value::PropertyBag | Value::Unserialized(_) => json.is_null(),
                Value::PointedValues(_) => return Err("no fixture has these".to_owned()),
                Value::Array(array) => match &array.items {
                    Items::Bool(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::I8(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::U8(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::I16(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::U16(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::I32(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::U32(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::I64(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::U64(v) => list(v.iter().map(|v| (*v).into()).collect()),
                    Items::F32(v) => floats(v, json),
                    Items::Vector4(v) => {
                        v.len() == json.as_array().unwrap().len()
                            && (v.iter().zip(json.as_array().unwrap()))
                                .all(|(v, json)| floats(&components(&[*v]), json))
                    }
                    Items::Records(v) => {
                        let json = json.as_array().unwrap();
                        v.iter().zip(json).try_for_each(|(v, json)| self.record(v, json))?;
                        v.len() == json.len()
                    }
                    Items::Values(v) => {
                        let json = json.as_array().unwrap();
                        for (v, json) in v.iter().zip(json) {
                            if !self.value(v, json)? {
                                return Ok(false);
                            }
                        }
                        v.len() == json.len()
                    }
                },
            })
        }
    }

    let objects = objects.as_array().unwrap();
    let mut matcher = Matcher { ids: vec![None; objects.len()] };
    matcher.ids[0] = Some(root);
    for (index, json) in objects.iter().enumerate() {
        let id = matcher.ids[index].ok_or_else(|| format!("Nothing leads to object {index}"))?;
        matcher.record(&graph[id], json)?;
    }
    let ids: HashSet<_> = matcher.ids.iter().collect();
    assert_eq!(ids.len(), objects.len(), "Two objects are one");
    assert_eq!(graph.len(), objects.len());
    Ok(())
}

#[test]
fn packfiles_match_csharp() {
    let mut games = PACKFILE_GAMES.to_vec();
    games.extend([("ds3_small", &profile::DS3), ("ds3_big_endian", &profile::DS3), ("des_types", &profile::DES)]);
    for (name, game) in games {
        let data = fixture(&format!("packfile/{name}.hkx"));
        let document = HavokDocument::read(&data, game, None).unwrap();
        // DeS's 5.1 files are told apart by their version, not by the game
        assert!(document.profile == game, "{name}");
        let expected = json(&format!("packfile/{name}.json"));
        assert_eq!(expected["Game"], game.game);
        compare_with_json(&document.objects, document.root, &expected["Objects"])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let order: Vec<&str> = document.objects.iter().map(|(_, object)| &*object.ty().data().identity).collect();
        assert_eq!(order, strings(&expected["FileOrder"]), "{name}");
        assert_same_file(name, &document.write().unwrap(), &data);
    }
}

/// Adds what the generator's Extend does: a named variant with a class the file doesn't have yet.
fn extend(document: &mut HavokDocument) {
    let objects = &mut document.objects;
    let added = objects.create("hkaAnimationContainer").unwrap();
    let mut variant = objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "Added").unwrap();
    variant.set("className", "hkaAnimationContainer").unwrap();
    variant.set("variant", added).unwrap();
    objects[document.root].list_mut::<Record>("namedVariants").unwrap().push(variant);
}

#[test]
fn edited_and_unpreserved_packfiles_match_csharp() {
    let mut document = HavokDocument::read(&fixture("packfile/ds3_small.hkx"), &profile::DS3, None).unwrap();
    extend(&mut document);
    assert_same_file("ds3_edited", &document.write().unwrap(), &fixture("packfile/ds3_edited.hkx"));

    // Members that aren't serialized, and array flags, are kept, unless they are asked not to be
    let data = fixture("packfile/ds3_unserialized.hkx");
    let document = HavokDocument::read(&data, &profile::DS3, None).unwrap();
    assert_same_file("ds3_unserialized", &document.write().unwrap(), &data);
    let HavokSource::Packfile(source) = &document.source else { panic!() };
    let written = packfile::write(&document.objects, document.root, source.as_ref(), false).unwrap();
    assert_same_file("ds3_unserialized_hkx2", &written, &fixture("packfile/ds3_unserialized_hkx2.hkx"));

    let data = fixture("packfile/ds3_hkx2.hkx");
    let file = packfile::read(&data, profile::DS3.registry()).unwrap();
    let written = packfile::write(&file.objects, file.root, None, false).unwrap();
    assert_same_file("ds3_hkx2", &written, &data);
}

#[test]
fn packfile_types_sections_are_kept() {
    let file = packfile::read(&fixture("packfile/des_types.hkx"), profile::DES.registry()).unwrap();
    let expected = HashMap::from([("hkaSkeleton".to_owned(), 0), ("hkaAnimationContainer".to_owned(), 0x30)]);
    assert_eq!(file.source.types.classes, expected);
    assert_eq!(file.source.data_table_lengths, [0x400, 0x100, 0xB0]);
    assert!(file.source.globals_in_member_order);
}

#[test]
fn tagfiles_match_csharp() {
    for (name, game) in TAGFILE_GAMES {
        let data = fixture(&format!("tagfile/{name}.hkx"));
        let document = HavokDocument::read(&data, game, None).unwrap();
        let expected = json(&format!("tagfile/{name}.json"));
        compare_with_json(&document.objects, document.root, &expected["Objects"])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_same_file(name, &document.write().unwrap(), &data);

        // Without the file's own types, they are written out from the registry
        let mut unsourced = document.clone();
        unsourced.source = HavokSource::Tagfile(None);
        assert_same_file(name, &unsourced.write().unwrap(), &data);

        let small = fixture(&format!("tagfile/{name}_small.hkx"));
        let mut edited = HavokDocument::read(&small, game, None).unwrap();
        assert_same_file(name, &edited.write().unwrap(), &small);
        extend(&mut edited);
        let expected = fixture(&format!("tagfile/{name}_edited.hkx"));
        assert_same_file(&format!("{name}_edited"), &edited.write().unwrap(), &expected);

        let no_bodies = fixture(&format!("tagfile/{name}_no_bodies.hkx"));
        let document = HavokDocument::read(&no_bodies, game, None).unwrap();
        assert_same_file(&format!("{name}_no_bodies"), &document.write().unwrap(), &no_bodies);
    }
}

#[test]
fn legacy_tagfiles_match_csharp() {
    let document = HavokDocument::read(&fixture("tagfile/er.hkx"), &profile::ER, None).unwrap();
    let dialect = &TagfileDialect::HK2018_LEGACY;
    let expected = fixture("tagfile/er_legacy.hkx");
    let written = tagfile::write(&document.objects, document.root, dialect, None, None).unwrap();
    assert_same_file("er_legacy", &written, &expected);

    let read = tagfile::read(&expected, profile::ER.registry(), dialect, None).unwrap();
    compare_graphs((&document.objects, document.root), (&read.objects, read.root)).unwrap();
}

#[test]
fn compendiums_match_csharp() {
    for (name, game) in TAGFILE_GAMES {
        let dialect = TagfileDialect::for_sdk(game.sdk).unwrap();
        let data = fixture(&format!("tagfile/{name}_compendium.hkx"));
        let compendium = Arc::new(file::read_compendium(&data, game).unwrap());
        assert_eq!(compendium.ids, [0x1122334455667788, 5]);
        assert_eq!(compendium.top_level_types.len(), 5);
        assert_same_file(name, &tagfile::write_compendium(&compendium, dialect).unwrap(), &data);
        // From its types rather than its bytes
        let rebuilt = HavokCompendium { type_section_bytes: None, ..HavokCompendium::clone(&compendium) };
        assert_same_file(name, &tagfile::write_compendium(&rebuilt, dialect).unwrap(), &data);

        let user = fixture(&format!("tagfile/{name}_uses_compendium.hkx"));
        assert!(HavokDocument::read(&user, game, None).is_err());
        let document = HavokDocument::read(&user, game, Some(&compendium)).unwrap();
        let expected = json(&format!("tagfile/{name}.json"));
        compare_with_json(&document.objects, document.root, &expected["Objects"])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_same_file(name, &document.write().unwrap(), &user);

        let other = Arc::new(HavokCompendium { ids: vec![9], ..HavokCompendium::clone(&compendium) });
        assert!(HavokDocument::read(&user, game, Some(&other)).is_err());

        let ty = |identity| game.registry().get(identity).unwrap();
        let partial = HavokCompendium {
            ids: vec![7],
            sdk: game.sdk,
            types: vec![None, Some(ty("hkaSkeleton")), Some(ty("char"))],
            top_level_types: vec![ty("hkaSkeleton")],
            type_section_bytes: None,
            member_extra_values: HashMap::new(),
        };
        let expected = fixture(&format!("tagfile/{name}_partial_compendium.hkx"));
        assert_same_file(name, &tagfile::write_compendium(&partial, dialect).unwrap(), &expected);
    }
}

#[test]
fn type_descriptions_match_csharp() {
    for (name, _) in TAGFILE_GAMES {
        let types = tagfile::read_type_descriptions(&fixture(&format!("tagfile/{name}.hkx"))).unwrap();
        let expected = strings(&json(&format!("tagfile/{name}_types.json")));
        assert_eq!(types.len(), expected.len(), "{name}");
        // The first is the null type
        for (index, expected) in expected.iter().enumerate().skip(1) {
            assert_eq!(describe(types.at(index).unwrap()), *expected, "{name}");
        }
        let compendium = tagfile::read_type_descriptions(&fixture(&format!("tagfile/{name}_uses_compendium.hkx")));
        assert!(compendium.unwrap().is_empty());
    }
}

#[test]
fn file_infos_match_csharp() {
    for entry in json("info.json").as_array().unwrap() {
        let data = match entry["File"].as_str() {
            Some(name) => fixture(name),
            None => entry["Bytes"].as_array().unwrap().iter().map(|b| b.as_u64().unwrap() as u8).collect(),
        };
        let (info, expected) = (HavokFileInfo::read(&data), &entry["Info"]);
        let context = format!("{entry}: {info:?}");
        assert_eq!(format!("{:?}", info.container), expected["Container"], "{context}");
        assert_eq!(format!("{:?}", info.sdk), expected["Sdk"], "{context}");
        assert_eq!(info.sdk_version, expected["SdkVersion"], "{context}");
        assert_eq!(info.header_version.unwrap_or(-1), expected["HeaderVersion"], "{context}");
        assert_eq!(info.pointer_size, expected["PointerSize"], "{context}");
        assert_eq!(info.big_endian, expected["BigEndian"], "{context}");
        assert_eq!(info.uses_compendium, expected["UsesCompendium"], "{context}");
        assert_eq!(info.compendium_ref, expected["CompendiumRef"], "{context}");
        assert_eq!(serde_json::to_value(&info.compendium_ids).unwrap(), expected["CompendiumIds"], "{context}");
        assert_eq!(serde_json::to_value(&info.class_names).unwrap(), expected["ClassNames"], "{context}");
        assert_eq!(info.magic, expected["Magic"], "{context}");
        assert_eq!(info.to_string(), expected["Text"], "{context}");
    }
}

#[test]
fn profiles_match_csharp() {
    let expected = json("profiles.json");
    let profiles: Vec<_> = HavokProfile::all().into_iter().chain([&profile::DES_51]).collect();
    assert_eq!(profiles.len(), expected.as_array().unwrap().len());
    for (profile, expected) in profiles.into_iter().zip(expected.as_array().unwrap()) {
        assert_eq!(profile.game, expected["Game"]);
        assert_eq!(format!("{:?}", profile.sdk), expected["Sdk"]);
        assert_eq!(format!("{:?}", profile.default_container), expected["DefaultContainer"]);
        assert_eq!(profile.pointer_size, expected["PointerSize"]);
        assert_eq!(profile.big_endian, expected["BigEndian"]);
        assert_eq!(profile.registry_file(), expected["RegistryFile"]);
        assert_eq!(profile.overlay_files().collect::<Vec<_>>(), strings(&expected["OverlayFiles"]));
        assert_eq!(profile.to_string(), expected["Text"]);
        for expected in expected["Files"].as_array().unwrap() {
            let version = expected["Version"].as_str().unwrap();
            let sdk = HavokSdk::from_version_string(version);
            assert_eq!(format!("{sdk:?}"), expected["Sdk"], "{version}");
            assert_eq!(sdk.is_in_scope(), expected["InScope"], "{version}");
            let info = HavokFileInfo { sdk, sdk_version: version.to_owned(), ..HavokFileInfo::default() };
            let used = file::profile_for(profile, &info).ok();
            assert_eq!(used.map(|p| p.game), expected["Game"].as_str(), "{profile} {version}");
            if let Some(used) = used {
                assert_eq!(used.overlay_files().collect::<Vec<_>>(), strings(&expected["OverlayFiles"]), "{version}");
            }
        }
    }
}

/// 2019 files give some members an extra value, which is kept from the file when its types are written out again.
#[test]
fn extra_values_of_members_match_csharp() {
    let data = fixture("tagfile/ac6_extra.hkx");
    let mut document = HavokDocument::read(&data, &profile::AC6, None).unwrap();
    let HavokSource::Tagfile(Some(tagfile::TagfileSource::Types(section))) = &document.source else { panic!() };
    let values = HashMap::from([("hkaSkeleton.name", 9), ("hkaSkeleton.bones", 209), ("hkaBone.name", 409)]);
    for (name, value) in values {
        assert_eq!(section.member_extra_values.get(name), Some(&value), "{name}");
    }
    assert_same_file("ac6_extra", &document.write().unwrap(), &data);
    extend(&mut document);
    assert_same_file("ac6_extra_edited", &document.write().unwrap(), &fixture("tagfile/ac6_extra_edited.hkx"));
}
