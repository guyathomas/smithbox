//! `tests/fixtures/query_core` is made by `parity-app/Generators/MapQueryCore.cs`: what the C# makes of values, what it
//! lists and finds in small projects, and the maps its mass edit writes. The maps are those of sb-msb's fixtures. A
//! long list is given as a hash of its lines.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use sb_containers::{dcx, ReadOptions};
use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::*;
use sb_fields::{EnumDesc, EnumOption, EnumRef, EnumRepr, EnumValue, FieldType, Value};
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_maps::meta::{FieldMeta, MapMeta};
use sb_maps::query_core::*;
use sb_maps::read::{find_map, MapFile, MapInfo};
use sb_msb::{Msb, MsbEntry};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{Text, VfsPath, WriteOptions};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;

// ---- Fixtures ----

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/query_core").join(name)
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fs::read(fixture_path(&format!("{name}.json"))).unwrap()).unwrap()
}

/// A map of sb-msb's fixtures, such as `er/full`.
fn map_bytes(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sb-msb/tests/fixtures/{name}.msb"))).unwrap()
}

fn read(game: ProjectType, data: &[u8]) -> MapFile {
    MapFile::read(game, data, &ReadOptions::default()).unwrap()
}

/// The fixtures have the names of games.
fn game<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<ProjectType, D::Error> {
    let name = String::deserialize(from)?;
    let game = (0..32).filter_map(|number| serde_json::from_value::<ProjectType>(number.into()).ok());
    Ok(game.into_iter().find(|game| format!("{game:?}") == name).unwrap())
}

/// FNV-1a.
fn hash(data: &[u8]) -> String {
    let hash = data
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

fn hash_lines(lines: &[String]) -> String {
    hash(lines.join("\n").as_bytes())
}

/// Says which of many cases are wrong, and not only the first.
#[derive(Default)]
struct Check {
    count: usize,
    wrong: Vec<String>,
}

impl Check {
    fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: impl std::fmt::Display, found: T, expected: T) {
        self.count += 1;
        if found != expected {
            self.wrong.push(format!("{what}: {found:?} instead of {expected:?}"));
        }
    }

    fn finish(self, at_least: usize) {
        let first = self.wrong.iter().take(30).cloned().collect::<Vec<_>>().join("\n");
        assert!(self.wrong.is_empty(), "{} of {} are wrong:\n{first}", self.wrong.len(), self.count);
        assert!(self.count >= at_least, "only {} cases", self.count);
    }
}

// ---- Values ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Numbers {
    singles: Vec<String>,
    doubles: Vec<String>,
    parsed: Vec<(String, Option<String>)>,
    lists: Vec<NumberList>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NumberList {
    text: String,
    numbers: Option<Vec<serde_json::Value>>,
}

#[test]
fn numbers_are_written_and_read_as_in_dotnet() {
    let numbers: Numbers = fixture("numbers");
    let mut check = Check::default();
    for single in &numbers.singles {
        let (bits, text) = single.split_once(' ').unwrap();
        let value = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
        check.eq(bits, value_text(&Value::F32(value)).as_str(), text);
    }
    for double in &numbers.doubles {
        let (bits, text) = double.split_once(' ').unwrap();
        let value = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
        check.eq(bits, value_text(&Value::F64(value)).as_str(), text);
    }
    for (text, bits) in &numbers.parsed {
        let bits = bits.as_ref().map(|bits| f64::from_bits(u64::from_str_radix(bits, 16).unwrap()));
        // As text, so that NaN is NaN and 0 isn't -0
        check.eq(format!("{text:?}"), format!("{:?}", parse_number(text)), format!("{bits:?}"));
    }
    for list in &numbers.lists {
        let number = |number: &serde_json::Value| match number.as_str() {
            Some(name) => parse_number(name).unwrap(),
            None => number.as_f64().unwrap(),
        };
        let expected = list.numbers.as_ref().map(|numbers| numbers.iter().map(number).collect::<Vec<_>>());
        check.eq(&list.text, format!("{:?}", parse_numbers(&list.text)), format!("{expected:?}"));
    }
    check.finish(600);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EnumType {
    name: String,
    repr: String,
    options: BTreeMap<String, i64>,
}

/// The types of the fixtures by their .NET names.
struct Types(HashMap<String, FieldType>);

impl Types {
    fn new(enums: Vec<EnumType>) -> Self {
        let simple = [
            FieldType::I8,
            FieldType::U8,
            FieldType::I16,
            FieldType::U16,
            FieldType::I32,
            FieldType::U32,
            FieldType::I64,
            FieldType::U64,
            FieldType::F32,
            FieldType::F64,
            FieldType::Bool,
            FieldType::String,
            FieldType::Vector2,
            FieldType::Vector3,
            FieldType::Vector4,
            FieldType::Color,
        ];
        let of_enum = |ty: EnumType| {
            let repr = match ty.repr.as_str() {
                "Byte" => EnumRepr::U8,
                "UInt32" => EnumRepr::U32,
                "Int16" => EnumRepr::I16,
                repr => panic!("{repr}"),
            };
            let mut options: Vec<_> =
                ty.options.into_iter().map(|(name, value)| EnumOption { name: name.into(), value }).collect();
            options.sort_by_key(|option| option.value);
            let name = format!("Smithbox.Test+{}", ty.name).into();
            FieldType::Enum(EnumRef::Shared(Arc::new(EnumDesc { name, repr, options: options.into(), closed: false })))
        };
        let types = simple.into_iter().chain(enums.into_iter().map(of_enum));
        Self(types.map(|ty| (type_name(&ty).to_owned(), ty)).collect())
    }

    /// A value from the text that the fixture has for it.
    fn value(&self, ty: &str, text: Option<&str>) -> Value {
        let ty = &self.0[ty];
        let Some(text) = text else { return Value::Null };
        let parts = || text.split(", ").map(|part| part.parse::<f32>().unwrap()).collect::<Vec<_>>();
        match ty {
            FieldType::Enum(ty) => EnumValue { ty: ty.clone(), value: text.parse().unwrap() }.into(),
            FieldType::Vector2 => Vector2 { x: parts()[0], y: parts()[1] }.into(),
            FieldType::Vector3 => Vector3 { x: parts()[0], y: parts()[1], z: parts()[2] }.into(),
            FieldType::Vector4 => Vector4 { x: parts()[0], y: parts()[1], z: parts()[2], w: parts()[3] }.into(),
            FieldType::Color => {
                let [r, g, b, a] = parts()[..] else { panic!("{text}") };
                Color { r: r as u8, g: g as u8, b: b as u8, a: a as u8 }.into()
            }
            FieldType::String => text.into(),
            FieldType::Bool => Value::Bool(text == "True"),
            FieldType::F32 => Value::F32(text.parse().unwrap()),
            FieldType::F64 => Value::F64(text.parse().unwrap()),
            ty => ty.parse(text).unwrap(),
        }
    }
}

/// The type, the literal, its text, its enum name and how it is shown.
type ValueCase = (String, Option<String>, String, Option<String>, String);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Comparisons {
    enums: Vec<EnumType>,
    values: Vec<ValueCase>,
    cases: Vec<ComparisonCase>,
    ranges: Vec<(Option<String>, Option<String>, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ComparisonCase {
    text: Option<String>,
    /// A digit for each value, by the name of the comparison, with a `!` for exact.
    matches: BTreeMap<String, String>,
}

#[test]
fn values_compare_as_in_csharp() {
    let fixture: Comparisons = fixture("comparisons");
    let types = Types::new(fixture.enums);
    let mut check = Check::default();
    let mut values = Vec::new();
    for (ty, literal, text, name, shown) in &fixture.values {
        let value = types.value(ty, literal.as_deref());
        check.eq(format!("{ty} {literal:?}"), &value_text(&value), text);
        check.eq(format!("{ty} {literal:?} shown"), &shown_value(&value), shown);
        let found = if let Value::Enum(value) = &value { Some(enum_name(value).into_owned()) } else { None };
        check.eq(format!("{ty} {literal:?} name"), &found, name);
        values.push(value);
    }

    let mut compare = |test: ValueTest, expected: &str, what: &str| {
        assert_eq!(expected.len(), values.len());
        for (value, expected) in values.iter().zip(expected.chars()) {
            check.eq(format!("{value:?} {what}"), test.matches(value), expected == '1');
        }
    };
    for case in &fixture.cases {
        for (name, expected) in &case.matches {
            let comparison: Comparison = serde_json::from_value(name.trim_end_matches('!').into()).unwrap();
            let text = case.text.as_deref().unwrap_or_default();
            compare(ValueTest::new(comparison, text, "", name.ends_with('!')), expected, &format!("{name} {text:?}"));
        }
    }
    for (low, high, expected) in &fixture.ranges {
        let (low, high) = (low.as_deref().unwrap_or_default(), high.as_deref().unwrap_or_default());
        let what = format!("from {low:?} to {high:?}");
        compare(ValueTest::new(Comparison::Between, low, high, false), expected, &what);
    }
    check.finish(40_000);
}

type Pair = (Option<String>, Option<String>);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Operations {
    enums: Vec<EnumType>,
    drawn: Vec<Vec<f64>>,
    operands: Vec<Option<String>>,
    two_operands: Vec<Pair>,
    text_operands: Vec<Option<String>>,
    replacements: Vec<Pair>,
    flags: Vec<Option<String>>,
    enum_texts: Vec<Option<String>>,
    operators: BTreeMap<String, Vec<Operator>>,
    kinds: BTreeMap<String, FieldKind>,
    floats: Vec<String>,
    rounded: Vec<String>,
    reasons: Vec<String>,
    results: Vec<OperationCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OperationCase {
    #[serde(rename = "Type")]
    ty: String,
    value: Option<String>,
    operator: Operator,
    /// A line for each input. `!3` is the reason with that number.
    results: String,
}

impl Operations {
    /// The inputs of a case, which the fixture has once for all.
    fn inputs(&self, kind: FieldKind, operator: Operator) -> Vec<Pair> {
        let single = |values: &[Option<String>]| values.iter().map(|value| (value.clone(), None)).collect();
        if kind == FieldKind::Unsupported || !Operator::of(kind).contains(&operator) {
            return vec![(Some("1".into()), Some("2".into()))];
        }
        match (kind, operator) {
            (_, Operator::Toggle) => vec![(None, None)],
            (_, Operator::SetRandom | Operator::AddRandom) => self.two_operands.clone(),
            (_, Operator::Replace) => self.replacements.clone(),
            (FieldKind::Text, _) => single(&self.text_operands),
            (FieldKind::Bool, _) => single(&self.flags),
            (FieldKind::Enum, _) => single(&self.enum_texts),
            _ => single(&self.operands),
        }
    }
}

/// Gives the same numbers in the same order each time.
struct Fixed<'a>(&'a [f64], usize);

impl RandomSource for Fixed<'_> {
    fn next_f64(&mut self) -> f64 {
        self.1 += 1;
        self.0[(self.1 - 1) % self.0.len()]
    }
}

/// Numbers that the C# cuts off to make them fit an enum. Here they aren't options.
fn is_cut_off(ty: &str, text: &str) -> bool {
    match ty {
        "Small" => ["256", "4294967295", "4294967296", "65535", "65536", "32768", "-32768", "-32769"].contains(&text),
        "Wide" => text == "4294967296",
        "Signed" => ["4294967295", "4294967296", "65536", "-32769"].contains(&text),
        _ => false,
    }
}

#[test]
fn steps_give_what_they_give_in_csharp() {
    let mut fixture: Operations = fixture("operations");
    let types = Types::new(std::mem::take(&mut fixture.enums));
    let text = localized();
    let mut check = Check::default();
    for (ty, kind) in &fixture.kinds {
        check.eq(ty, FieldKind::of(&types.0[ty]), *kind);
        let operators = &fixture.operators[&format!("{kind:?}")];
        check.eq(format!("{kind:?}"), Operator::of(*kind), operators);
    }

    let show = |result: std::result::Result<Value, SkipReason>| match result {
        Ok(value) => shown_value(&value),
        Err(reason) => format!("!{}", reason.text(&text)),
    };
    let mut cut_off = 0;
    for case in &fixture.results {
        let ty = &types.0[&case.ty];
        let value = types.value(&case.ty, case.value.as_deref());
        let inputs = fixture.inputs(FieldKind::of(ty), case.operator);
        let results: Vec<_> = case.results.split('\n').collect();
        assert_eq!(inputs.len(), results.len(), "{} {:?}", case.ty, case.operator);
        for ((first, second), expected) in inputs.into_iter().zip(results) {
            let what = format!("{} {:?} {:?} {first:?} {second:?}", case.ty, case.value, case.operator);
            let step = EditStep {
                field: "Field".into(),
                operator: case.operator,
                value: first.unwrap_or_default(),
                value2: second.unwrap_or_default(),
            };
            let expected: Vec<_> = expected.split(" / ").collect();
            for (expected, drawn) in expected.iter().zip(&fixture.drawn) {
                let found = show(step.apply(ty, &value, &mut Fixed(drawn, 0)));
                if is_cut_off(&case.ty, step.value.trim()) {
                    assert!(found.contains("isn't an option of"), "{what}: {found}");
                    cut_off += 1;
                    continue;
                }
                let reason = expected.strip_prefix('!').and_then(|number| number.parse::<usize>().ok());
                let expected = reason.map_or(expected.to_string(), |number| format!("!{}", fixture.reasons[number]));
                check.eq(&what, found, expected);
            }
        }
    }
    assert!(cut_off > 10);

    let numbers = ["SByte", "Byte", "Int16", "UInt16", "Int32", "UInt32", "Int64", "UInt64", "Single", "Double"];
    for (ty, expected) in numbers.iter().zip(&fixture.rounded) {
        for (bits, expected) in fixture.floats.iter().zip(expected.split('|')) {
            let number = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
            let (ty, set) = (&types.0[*ty], step("", Operator::Set, &value_text(&Value::F64(number))));
            let found = show(set.apply(ty, &ty.parse("0").unwrap(), &mut Fixed(&[], 0)));
            check.eq(format!("{} {number}", type_name(ty)), found.trim_start_matches('!'), expected);
        }
    }
    check.finish(4_000);
}

/// Some enums of other files only have their named values. The preview refuses what the write would.
#[test]
fn an_enum_that_only_has_named_values_takes_no_others() {
    let option = |name: &'static str, value| EnumOption { name: name.into(), value };
    let options = vec![option("Grapple", 1), option("Hang", 2), option("Hug", 4)];
    let desc = EnumDesc { name: "Test+Edge".into(), repr: EnumRepr::U8, options: options.into(), closed: true };
    let open = EnumDesc { closed: false, ..desc.clone() };
    let set = |desc: &EnumDesc, text: &str| {
        let ty = EnumRef::Shared(Arc::new(desc.clone()));
        let old = EnumValue { ty: ty.clone(), value: 1 }.into();
        let new = step("", Operator::Set, text).apply(&FieldType::Enum(ty), &old, &mut Random::with_seed(0));
        new.map(|value| value.as_integer().unwrap()).ok()
    };
    for (text, in_open, in_closed) in [
        ("hug", Some(4), Some(4)),
        ("2", Some(2), Some(2)),
        ("3", Some(3), None),
        ("Grapple, Hang", Some(3), None),
        ("hug, Hug", Some(4), Some(4)),
        ("-1", Some(255), None),
        ("300", None, None),
    ] {
        assert_eq!((set(&open, text), set(&desc, text)), (in_open, in_closed), "{text}");
    }
}

// ---- Fields ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FieldFile {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    entries: Vec<String>,
}

fn each_entry(map: &MapFile, mut visit: impl FnMut(String, &dyn sb_msb::MsbEntry)) {
    for category in Category::ALL {
        for (index, entry) in sb_maps::read::entries(category.param(map)).enumerate() {
            visit(format!("{category:?} {index} {} {}", entry.kind().name, entry.name()), entry);
        }
    }
}

fn field_line(field: &QueryField) -> String {
    let QueryField { info, .. } = field;
    let index = info.index.map_or("-1".into(), |index| index.to_string());
    let (kind, ty) = (FieldKind::of(&info.ty), type_name(&info.ty));
    let (path, name, display_name) = (&info.path, &info.name, &info.display_name);
    let owner = format!("{}.{}[{index}]", info.owner, info.property);
    format!("{path}|{name}|{display_name}|{}|{}|{ty}|{kind:?}|{owner}", field.text(), field.shown())
}

fn compare_fields(check: &mut Check, name: &str, file: &FieldFile, names: &dyn FieldNames, with_names: bool) {
    let mut expected = file.entries.iter();
    let map = read(file.game, &map_bytes(name));
    each_entry(&map, |entry, object| {
        let expected: Vec<_> = expected.next().unwrap().split('|').collect();
        // A region without data refers to nothing here, and to the first region in the C#
        if name == "ac6/branches" && entry.ends_with("WindSFX without") {
            return;
        }
        let lines: Vec<_> = fields(object, names).iter().map(field_line).collect();
        let hashed = if with_names { 3 } else { 2 };
        check.eq(name, entry.as_str(), expected[0]);
        if !with_names {
            check.eq(format!("{name} {entry} count"), lines.len(), expected[1].parse().unwrap());
        }
        check.eq(format!("{name} {entry}"), hash_lines(&lines).as_str(), expected[hashed]);
    });
    assert_eq!(expected.next(), None);
}

#[test]
fn every_entry_of_every_game_has_the_fields_of_csharp() {
    let files: BTreeMap<String, FieldFile> = fixture("fields");
    let mut check = Check::default();
    for (name, file) in &files {
        compare_fields(&mut check, name, file, &(), false);
    }
    check.finish(4_600);
}

/// With the files that come with the program.
#[test]
fn every_entry_has_the_known_names_of_csharp() {
    let files: BTreeMap<String, FieldFile> = fixture("fields");
    let mut check = Check::default();
    for (name, file) in files.iter().filter(|(name, _)| name.ends_with("full")) {
        let (meta, warnings) = MapMeta::load(file.game, &localized());
        assert_eq!(warnings, []);
        compare_fields(&mut check, name, file, &meta, true);
    }
    check.finish(1_000);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Lists {
    /// The class, the field, its other name and whether it is an index.
    meta: Vec<String>,
    lists: Vec<FieldList>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FieldList {
    entry: String,
    fields: Vec<String>,
}

/// What the fixtures know of a few fields.
struct SomeNames(HashMap<(String, String), FieldMeta>);

impl SomeNames {
    fn new() -> Self {
        let lists: Lists = fixture("lists");
        let meta = lists.meta.iter().map(|line| {
            let [owner, field, name, is_index] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let mut known = FieldMeta::default();
            (known.alt_name, known.is_index) = ((!name.is_empty()).then(|| name.to_owned()), is_index == "True");
            ((owner.to_owned(), field.to_owned()), known)
        });
        Self(meta.collect())
    }
}

impl FieldNames for SomeNames {
    fn field(&self, owner: &str, field: &str) -> Option<&FieldMeta> {
        self.0.get(&(owner.to_owned(), field.to_owned()))
    }
}

#[test]
fn fields_have_the_names_that_are_known() {
    let lists: Lists = fixture("lists");
    let names = SomeNames::new();
    let mut expected: HashMap<_, _> = lists.lists.into_iter().map(|list| (list.entry, list.fields)).collect();
    let map = read(ProjectType::ER, &map_bytes("er/full"));
    let mut check = Check::default();
    each_entry(&map, |entry, object| {
        let Some(expected) = expected.remove(&entry) else { return };
        let fields = fields(object, &names);
        for (field, expected) in fields.iter().zip(&expected) {
            check.eq(&entry, &field_line(field), expected);
            check.eq(&entry, field_at(object, &field.info.path, &names).as_ref(), Some(field));
        }
        check.eq(&entry, fields.len(), expected.len());
        assert_eq!(field_at(object, "Nothing", &names), None);
    });
    assert!(expected.is_empty());
    check.finish(300);
}

// ---- Projects ----

fn localized() -> Text {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &std::env::temp_dir().join("query-core-settings"));
    let localization = shared.get::<Localization>();
    Arc::new(move |key, args| {
        let args: Vec<_> = args.iter().map(|arg| arg as &dyn Argument).collect();
        localization.format(key, &args)
    })
}

fn write(path: PathBuf, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

/// A project in a folder of its own.
struct World {
    folder: PathBuf,
    project: ProjectModel,
    text: Text,
    options: ReadOptions,
}

impl World {
    /// With these maps in its folder.
    fn new(game: ProjectType, maps: &[(&str, &[u8])], aliases: &[(&str, &[(&str, &str)])]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("query-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);

        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (name, data) in maps {
            write(folder.join("project").join(map_path(game, name)), data);
        }
        for (name, entries) in aliases {
            let entries: Vec<_> =
                entries.iter().map(|(id, name)| serde_json::json!({ "ID": id, "Name": name })).collect();
            let path = folder.join(format!("project/.smithbox/Assets/Aliases/{name}.json"));
            write(path, &serde_json::to_vec(&entries).unwrap());
        }

        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let mut settings = (*shared.get::<Settings>()).clone();
        settings.project.Project_Alias_Editor_Use_Base_Source = false;
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let text = localized();
        let (project, _) = ProjectModel::open(&descriptor, &settings, &text, |_| Ok(())).unwrap();
        Self { folder, project, text, options: ReadOptions::default() }
    }

    fn save(&self, map: &str, data: &[u8]) {
        write(self.folder.join("project").join(map_path(self.game(), map)), data);
    }

    fn access<'a>(&'a self, names: &'a dyn FieldNames, editor: Option<&'a dyn EditorMaps>) -> MapAccess<'a> {
        MapAccess { project: &self.project, names, editor, options: &self.options, text: &self.text }
    }

    fn game(&self) -> ProjectType {
        self.project.descriptor.project_type
    }

    /// The file of a map without its compression.
    fn saved(&self, name: &str) -> Vec<u8> {
        let data = fs::read(self.folder.join("project").join(map_path(self.game(), name))).unwrap();
        dcx::unwrap_dcx(&data, &self.options).unwrap().0.into_owned()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn map_path(game: ProjectType, name: &str) -> String {
    match game {
        ProjectType::DES | ProjectType::DS2S => format!("map/{name}/{name}.msb"),
        ProjectType::DS1 => format!("map/MapStudio/{name}.msb"),
        _ => format!("map/mapstudio/{name}.msb.dcx"),
    }
}

/// Collects what a search finds.
fn find(
    access: &MapAccess,
    filter: &dyn QueryFilter,
    sources: &[Source],
    max: usize,
) -> (Vec<QueryMatch>, SearchSummary) {
    let mut found = Vec::new();
    let summary = search(access, filter, sources, max, &(), &mut |matched| found.push(matched)).unwrap();
    assert_eq!(summary.count, found.len());
    (found, summary)
}

fn labels(found: &[QueryMatch]) -> Vec<String> {
    let label = |found: &QueryMatch| {
        let QueryMatch { map, entry, label, .. } = found;
        format!("{} {:?} {}: {label}", map.name, entry.category, entry.index)
    };
    found.iter().map(label).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Searches {
    queries: Vec<SearchCase>,
    finds: Vec<SearchCase>,
    fields: Vec<HashedList>,
    plans: Vec<PlanCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SearchCase {
    query: serde_json::Value,
    max: usize,
    truncated: bool,
    progress: usize,
    count: usize,
    hash: String,
    labels: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct HashedList {
    count: usize,
    hash: String,
    start: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlanCase {
    find: usize,
    steps: serde_json::Value,
    changes: Vec<String>,
    skips: Vec<String>,
    objects: usize,
    unchanged: usize,
    map_count: usize,
}

/// Inputs of the C#, whose members begin with a capital.
fn inputs<T: DeserializeOwned>(value: &serde_json::Value) -> T {
    fn renamed(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(members) => {
                let name = |name: &str| format!("{}{}", name[..1].to_lowercase(), &name[1..]);
                members.iter().map(|(key, value)| (name(key), renamed(value))).collect::<serde_json::Map<_, _>>().into()
            }
            serde_json::Value::Array(items) => items.iter().map(renamed).collect(),
            value => value.clone(),
        }
    }
    serde_json::from_value(renamed(value)).unwrap()
}

/// The project that the searches of the fixtures are run on.
fn searched_world() -> (World, Vec<Source>) {
    let small = fs::read(fixture_path("small.msb")).unwrap();
    let large = map_bytes("er/full");
    let maps: [(&str, &[u8]); 4] =
        [("m10_01_00_00", &small), ("m10_00_00_00", &small), ("m10_03_00_00", &[1, 2, 3, 4]), ("m60_00_00_00", &large)];
    let aliases: [(&str, &[(&str, &str)]); 4] = [
        ("Characters", &[("c1000", "Soldier"), ("C1001", "Knight"), ("aeg001_001", "")]),
        ("Assets", &[("AEG001_001", "Chest"), ("c1001", "Not this")]),
        ("MapPieces", &[("m000010", "Rock")]),
        ("MapNames", &[("m10_00_00_00", "Limgrave"), ("M10_01_00_00", "Stormveil")]),
    ];
    let world = World::new(ProjectType::ER, &maps, &aliases);
    // The list of files has the other maps of the game too, which aren't there
    let names = ["m10_00_00_00", "m10_01_00_00", "m10_02_00_00", "m10_03_00_00", "m60_00_00_00"];
    let mut sources = all_sources(&world.project, None);
    sources.retain(|source| names.contains(&source.map.name.as_str()));
    let path = VfsPath::new("/map/mapstudio/m10_02_00_00.msb.dcx").unwrap();
    sources.insert(2, Source::new(MapInfo { name: "m10_02_00_00".into(), alias: String::new(), path }, None));
    let found: Vec<_> = sources.iter().map(|source| source.map.name.as_str()).collect();
    assert_eq!(found, names);
    (world, sources)
}

/// Remembers how far it was.
#[derive(Default)]
struct Progress(AtomicUsize);

impl Monitor for Progress {
    fn progress(&self, done: usize, all: usize) {
        assert_eq!(all, 5);
        self.0.fetch_max(done, Relaxed);
    }
}

fn check_search(
    check: &mut Check,
    world: &World,
    sources: &[Source],
    case: &SearchCase,
    filter: &dyn QueryFilter,
) -> Vec<QueryMatch> {
    let names = SomeNames::new();
    let progress = Progress::default();
    let mut found = Vec::new();
    let access = world.access(&names, None);
    let summary = search(&access, filter, sources, case.max, &progress, &mut |matched| found.push(matched)).unwrap();
    let labels = labels(&found);
    let what = &case.query;
    for (label, expected) in labels.iter().zip(&case.labels) {
        check.eq(what, label, expected);
    }
    check.eq(what, summary.count, case.count);
    check.eq(what, summary.truncated, case.truncated);
    check.eq(what, hash_lines(&labels), case.hash.clone());
    if !summary.truncated {
        check.eq(what, progress.0.into_inner(), case.progress);
        let damaged: Vec<_> = summary.failed.iter().map(|failure| failure.map.as_str()).collect();
        let expected: &[&str] = if filter.match_map("m10_03_00_00", "") { &["m10_03_00_00"] } else { &[] };
        check.eq(what, damaged.as_slice(), expected);
    }
    found
}

#[test]
fn searches_and_plans_give_what_they_give_in_csharp() {
    let fixture: Searches = fixture("searches");
    let (world, sources) = searched_world();
    let mut check = Check::default();
    for case in &fixture.queries {
        let query: Query = inputs(&case.query);
        assert!(query.has_any());
        check_search(&mut check, &world, &sources, case, &*query.filter());
    }

    let mut finds = Vec::new();
    for (case, expected) in fixture.finds.iter().zip(&fixture.fields) {
        let filter: MassEditFilter = inputs(&case.query);
        let found = check_search(&mut check, &world, &sources, case, &*filter.filter(None));
        let line = |field: MatchedField| {
            let info = &field.info;
            format!("{}|{}|{}|{:?}|{}", info.path, info.display_name, type_name(&info.ty), field.kind, field.count)
        };
        let lines: Vec<_> = matched_fields(&found).into_iter().map(line).collect();
        check.eq("fields", lines.len(), expected.count);
        check.eq("fields", &lines[..expected.start.len()], &expected.start);
        check.eq("fields", &hash_lines(&lines), &expected.hash);
        finds.push(found);
    }

    for case in &fixture.plans {
        let found = &finds[case.find];
        let steps: Vec<EditStep> = inputs(&case.steps);
        let plan = plan(found, &steps, &mut Random::new());
        let name = |at: usize| format!("{} {}", found[at].map.name, found[at].entry.name);
        let change = |change: &PlannedChange| {
            let (path, old, new) = (&change.field.path, change.old_text(), change.new_text());
            format!("{}: {path} {old} -> {new}", name(change.found))
        };
        let changes: Vec<_> = plan.changes.iter().map(change).collect();
        let skip = |skip: &PlannedSkip| format!("{}: {}", name(skip.found), skip.reason.text(&world.text));
        let skips: Vec<_> = plan.skips.iter().map(skip).collect();
        check.eq(&case.steps, &changes, &case.changes);
        check.eq(&case.steps, &skips, &case.skips);
        check.eq(
            &case.steps,
            (plan.changed, plan.unchanged, plan.maps),
            (case.objects, case.unchanged, case.map_count),
        );
    }
    check.finish(300);
}

// ---- Edits of files ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edits {
    changes: Vec<EditCase>,
    maps: Vec<EditedMap>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditCase {
    name: String,
    category: QueryCategory,
    find: String,
    /// `None` deletes what is found.
    steps: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditedMap {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    file: String,
    prepared: String,
    /// For each change: the matches, those that were changed and those that were stale; the hash of the map; the
    /// errors.
    cases: Vec<String>,
}

/// The map with models that the C# has a rule for, in the order it writes them in, as it leaves out others.
fn prepared(game: ProjectType, name: &str) -> Vec<u8> {
    let mut map = read(game, &map_bytes(name));
    let mut names: HashMap<String, String> = HashMap::new();
    for index in 0..map.models().len() {
        let model = map.models_mut().entry_mut(index).unwrap();
        let next = format!("m{:06}", names.len());
        let new = names.entry(model.name().to_owned()).or_insert(next).clone();
        model.set_name(new);
    }
    for index in 0..map.parts().len() {
        let part = map.parts_mut().entry_mut(index).unwrap();
        if let Ok(Value::String(model)) = sb_fields::get(part, "ModelName") {
            if !model.is_empty() {
                sb_fields::set(part, "ModelName", names[&model].as_str().into()).unwrap();
            }
        }
    }
    // The C# forgets the version of the events when it saves. The maps have to be the same but for the edit
    if let (MapFile::NR(msb), MapFile::NR(new)) = (&mut map, MapFile::new(game).unwrap()) {
        msb.events.version = new.events.version;
    }
    map.to_bytes().unwrap()
}

const MAP: &str = "m10_00_00_00";

fn check_edits(run: impl Fn(&EditCase) -> bool) {
    let fixture: Edits = fixture("edits");
    let mut check = Check::default();
    for map in &fixture.maps {
        let data = prepared(map.game, &map.file);
        check.eq(&map.file, &hash(&data), &map.prepared);
        let world = World::new(map.game, &[(MAP, &data)], &[]);
        let access = world.access(&(), None);
        let sources = all_sources(&world.project, None);
        for (case, expected) in fixture.changes.iter().zip(&map.cases) {
            if !run(case) {
                continue;
            }
            let what = format!("{} {}", map.file, case.name);
            world.save(MAP, &data);
            let filter = MassEditFilter { category: case.category, name: case.find.clone(), ..Default::default() };
            let (found, _) = find(&access, &*filter.filter(None), &sources, 0);
            check.eq(&what, unopened_maps(None, &found), vec![MAP.to_owned()]);
            let write = WriteOptions::default();
            let result = match &case.steps {
                None => apply_delete(&access, &found, &write, &()),
                Some(steps) => {
                    let plan = plan(&found, &inputs::<Vec<EditStep>>(steps), &mut Random::new());
                    apply_edit(&access, &found, &plan, &write, &())
                }
            };

            let [counts, written, failed] = expected.split('|').collect::<Vec<_>>()[..] else { panic!("{expected}") };
            check.eq(&what, format!("{} {} {}", found.len(), result.applied, result.stale).as_str(), counts);
            let expected = if written.is_empty() { &map.prepared } else { written };
            check.eq(&what, hash(&world.saved(MAP)).as_str(), expected);
            check.eq(&what, result.written.len(), usize::from(!written.is_empty()));
            check.eq(&what, result.failed.is_empty(), failed.is_empty());
            // The C# only names the entry that is missing for some
            if let (true, Some(failure)) = (failed.starts_with('"'), result.failed.first()) {
                check.eq(&what, failure.error.message.as_str(), failed);
            }
        }
    }
    check.finish(8);
}

const NEW_MODEL: &str = "A new model";

#[test]
fn edits_write_the_maps_that_csharp_writes() {
    check_edits(|case| case.name != NEW_MODEL);
}

#[test]
fn a_new_model_name_gives_the_map_a_model() {
    check_edits(|case| case.name == NEW_MODEL);
}

// ---- Maps that are open ----

struct OpenMap {
    info: MapInfo,
    state: OpenState,
    map: MapFile,
    first_id: u32,
}

/// Stands in for the Map Editor.
#[derive(Default)]
struct Editor(Mutex<Vec<OpenMap>>);

impl Editor {
    fn open(&self, world: &World, name: &str, state: OpenState) {
        let info = find_map(&world.project, name).unwrap();
        let map = read(world.game(), &world.saved(name));
        let mut maps = self.0.lock().unwrap();
        let first_id = 1000 * (maps.len() as u32 + 1);
        maps.push(OpenMap { info, state, map, first_id });
    }

    fn change(&self, name: &str, change: impl FnOnce(&mut MapFile)) {
        let mut maps = self.0.lock().unwrap();
        change(&mut maps.iter_mut().find(|open| open.info.name == name).unwrap().map);
    }

    fn close(&self, name: &str) {
        self.0.lock().unwrap().retain(|open| open.info.name != name);
    }
}

impl EditorMaps for Editor {
    fn open_maps(&self) -> Vec<MapInfo> {
        let maps = self.0.lock().unwrap();
        maps.iter().filter(|open| open.state == OpenState::Here).map(|open| open.info.clone()).collect()
    }

    fn state(&self, map: &str) -> OpenState {
        let maps = self.0.lock().unwrap();
        maps.iter().find(|open| open.info.name == map).map_or(OpenState::Closed, |open| open.state)
    }

    fn with_entries(&self, map: &str, read: &mut dyn FnMut(&[OpenEntry])) -> bool {
        let maps = self.0.lock().unwrap();
        let Some(open) = maps.iter().find(|open| open.info.name == map && open.state == OpenState::Here) else {
            return false;
        };
        let lists = Category::ALL.into_iter().flat_map(|category| {
            sb_maps::read::entries(category.param(&open.map)).map(move |object| (category, object))
        });
        let entries = (open.first_id..).zip(lists).map(|(id, (category, object))| OpenEntry { category, id, object });
        read(&entries.collect::<Vec<_>>());
        true
    }
}

const FIRST: &str = "m10_00_00_00";
const SECOND: &str = "m10_01_00_00";
const THIRD: &str = "m10_02_00_00";

/// A project with the same small map three times.
fn small_world() -> (World, Vec<u8>) {
    let small = fs::read(fixture_path("small.msb")).unwrap();
    let world = World::new(ProjectType::ER, &[(FIRST, &small), (SECOND, &small), (THIRD, &small)], &[]);
    (world, small)
}

/// The maps of a project that are there.
fn sources(world: &World, editor: Option<&dyn EditorMaps>) -> Vec<Source> {
    let is_there =
        |source: &Source| world.folder.join("project").join(map_path(world.game(), &source.map.name)).exists();
    all_sources(&world.project, editor).into_iter().filter(is_there).collect()
}

fn set(map: &mut MapFile, category: Category, name: &str, path: &str, value: impl Into<Value>) {
    let param = category.param_mut(map);
    let index = (0..param.len()).find(|index| param.entry(*index).unwrap().name() == name).unwrap();
    sb_fields::set(param.entry_mut(index).unwrap(), path, value.into()).unwrap();
}

fn get(map: &MapFile, category: Category, name: &str, path: &str) -> Value {
    let entry = sb_maps::read::entries(category.param(map)).find(|entry| entry.name() == name).unwrap();
    sb_fields::get(entry, path).unwrap()
}

fn step(field: &str, operator: Operator, value: &str) -> EditStep {
    EditStep { field: field.into(), operator, value: value.into(), value2: String::new() }
}

fn enemies() -> MassEditFilter {
    MassEditFilter { kind: "Enemy".into(), exact: true, ..Default::default() }
}

#[test]
fn an_open_map_is_searched_as_it_is_in_the_editor() {
    let (world, _) = small_world();
    let editor = Editor::default();
    editor.open(&world, SECOND, OpenState::Here);
    editor.open(&world, THIRD, OpenState::Elsewhere);
    for name in [SECOND, THIRD] {
        editor.change(name, |map| set(map, Category::Part, "c1000_9000", "EntityID", Value::U32(77)));
    }
    let access = world.access(&(), Some(&editor));
    let query = Query { field: "EntityID".into(), value: "77".into(), exact: true, ..Default::default() };

    // The copy of another view isn't this one's to look at
    let (found, _) = find(&access, &*query.filter(), &sources(&world, Some(&editor)), 0);
    assert_eq!(labels(&found), [format!("{SECOND} Part 1: c1000_9000  [Part: Enemy]  EntityID = 77")]);
    assert_eq!((found[0].entry.id, found[0].entry.index), (Some(2001 - 1000), 1));
    let open: Vec<_> = open_sources(&editor).into_iter().map(|source| source.map.name.clone()).collect();
    assert_eq!(open, [SECOND]);
    let (found, _) = find(&world.access(&(), None), &*query.filter(), &sources(&world, None), 0);
    assert_eq!(found.len(), 0);

    // Positions count within each list
    let query = Query { map: SECOND.into(), name: "Patrol".into(), ..Default::default() };
    let (found, _) = find(&access, &*query.filter(), &open_sources(&editor), 0);
    let map = read(ProjectType::ER, &world.saved(SECOND));
    let entry = Category::Event.param(&map).entry(found[0].entry.index).unwrap();
    assert_eq!((entry.name(), found[0].entry.id.is_some()), ("Patrol", true));

    // Closed after the list of maps was made: the file is all there is
    let listed = open_sources(&editor);
    editor.close(SECOND);
    let (found, _) = find(&access, &*query.filter(), &listed, 0);
    assert_eq!((found.len(), found[0].entry.id), (1, None));

    // The same as bytes
    let mut map = read(ProjectType::ER, &world.saved(FIRST));
    set(&mut map, Category::Part, "c1000_9000", "EntityID", Value::U32(78));
    let snapshot = MapSnapshot { map: FIRST.into(), version: 1, bytes: map.to_bytes().unwrap() };
    let source = Source::snapshot(find_map(&world.project, FIRST).unwrap(), snapshot.into());
    let query = Query { field: "EntityID".into(), value: "78".into(), exact: true, ..Default::default() };
    assert_eq!(find(&access, &*query.filter(), &[source], 0).0.len(), 1);
}

#[test]
fn only_the_selected_entries_match() {
    let (world, _) = small_world();
    let editor = Editor::default();
    editor.open(&world, FIRST, OpenState::Here);
    let access = world.access(&(), Some(&editor));
    let filter = enemies().filter(Some(HashSet::from([1002, 1003, 1011])));
    let (found, _) = find(&access, &*filter, &sources(&world, Some(&editor)), 0);
    let names: Vec<_> = found.iter().map(|found| (found.map.name.as_str(), found.entry.name.as_str())).collect();
    assert_eq!(names, [(FIRST, "c1001_9001"), (FIRST, "c1000_9002")]);
}

#[test]
fn an_edit_writes_files_and_hands_back_the_changes_of_open_maps() {
    let (world, small) = small_world();
    let editor = Editor::default();
    editor.open(&world, FIRST, OpenState::Here);
    editor.open(&world, THIRD, OpenState::Elsewhere);
    let access = world.access(&(), Some(&editor));
    let (found, _) = find(&access, &*enemies().filter(None), &sources(&world, Some(&editor)), 0);
    assert_eq!(found.len(), 15);
    assert_eq!(found[0].entry.label(&world.text), found[0].label);
    assert_eq!(unopened_maps(Some(&editor), &found), [SECOND]);

    let steps = [step("EntityID", Operator::Add, "10"), step("EntityGroupIDs[7]", Operator::Set, "5")];
    let plan = plan(&found, &steps, &mut Random::new());
    assert_eq!((plan.changes.len(), plan.changed, plan.maps), (30, 15, 3));

    // One has changed since in each copy, and one is gone
    editor.change(FIRST, |map| {
        set(map, Category::Part, "c1000_9000", "EntityID", Value::U32(1));
    });
    let mut second = read(ProjectType::ER, &small);
    set(&mut second, Category::Part, "c1000_9002", "EntityGroupIDs[7]", Value::U32(1));
    let gone = found.iter().position(|found| found.entry.name == "c1001_9001").unwrap();
    second.parts_mut().remove(found[gone].entry.index);
    world.save(SECOND, &second.to_bytes().unwrap());

    let result = apply_edit(&access, &found, &plan, &WriteOptions::default(), &());
    assert_eq!((result.applied, result.stale, result.other_view), (4 + 3, 1 + 2, 5));
    assert_eq!((result.written.as_slice(), result.failed.len()), ([SECOND.to_owned()].as_slice(), 0));
    assert!(!result.cancelled && result.deletions.is_empty());

    let first = &result.edits[0];
    assert_eq!((result.edits.len(), first.map.as_str(), first.entity), (4, FIRST, 1002));
    let change = |path: &str, old, new| FieldChange { path: path.into(), old: Value::U32(old), new: Value::U32(new) };
    assert_eq!(first.changes, [change("EntityID", 1001, 1011), change("EntityGroupIDs[7]", 0, 5)]);

    // Only what was planned is different in the file, and the other maps are as they were
    let written = read(ProjectType::ER, &world.saved(SECOND));
    for (name, id) in [("c1000_9000", 1010), ("c1001_9003", 1013), ("c1000_9004", 1014)] {
        for (path, value) in [("EntityID", id), ("EntityGroupIDs[7]", 5)] {
            assert_eq!(get(&written, Category::Part, name, path), Value::U32(value));
            set(&mut second, Category::Part, name, path, Value::U32(value));
        }
    }
    assert!(written == second);
    assert!(world.saved(FIRST) == small && world.saved(THIRD) == small);
}

#[test]
fn an_edit_finds_entries_that_moved() {
    let (world, small) = small_world();
    let access = world.access(&(), None);
    let filter = MassEditFilter { map: FIRST.into(), ..enemies() };
    let (found, _) = find(&access, &*filter.filter(None), &sources(&world, None), 0);
    let mut map = read(ProjectType::ER, &small);
    map.parts_mut().remove(0);
    world.save(FIRST, &map.to_bytes().unwrap());
    let plan = plan(&found, &[step("EntityID", Operator::Set, "9")], &mut Random::new());
    let result = apply_edit(&access, &found, &plan, &WriteOptions::default(), &());
    assert_eq!((result.applied, result.stale), (5, 0));
    let written = read(ProjectType::ER, &world.saved(FIRST));
    assert_eq!(get(&written, Category::Part, "c1000_9004", "EntityID"), Value::U32(9));

    // The same again has nothing to build on, and leaves the file alone
    let before = world.saved(FIRST);
    let result = apply_edit(&access, &found, &plan, &WriteOptions::default(), &());
    assert_eq!((result.applied, result.stale, result.written.len()), (0, 5, 0));
    assert!(world.saved(FIRST) == before);
}

#[test]
fn a_concurrent_update_to_an_unrelated_object_survives_the_direct_write() {
    // The field walk happens after reading the map and before serializing it.
    struct Writer {
        path: PathBuf,
        data: Vec<u8>,
        fired: AtomicBool,
    }
    impl FieldNames for Writer {
        fn field(&self, _owner: &str, _field: &str) -> Option<&FieldMeta> {
            if !self.fired.swap(true, Relaxed) {
                fs::write(&self.path, &self.data).unwrap();
            }
            None
        }
    }

    let (world, small) = small_world();
    let access = world.access(&(), None);
    let filter = MassEditFilter { map: FIRST.into(), name: "c1000_9004".into(), ..enemies() };
    let (found, _) = find(&access, &*filter.filter(None), &sources(&world, None), 0);
    assert_eq!(found.len(), 1);
    let mut external = read(ProjectType::ER, &small);
    set(&mut external, Category::Part, "c1000_9000", "EntityID", Value::U32(777));
    let writer = Writer {
        data: external.to_bytes().unwrap(),
        path: world.folder.join("project").join(map_path(ProjectType::ER, FIRST)),
        fired: AtomicBool::new(false),
    };
    let access = world.access(&writer, None);
    let result = apply_delete(&access, &found, &WriteOptions::default(), &());
    assert!(writer.fired.load(Relaxed));
    assert_eq!((result.applied, result.written.len(), result.failed.len()), (0, 0, 1));
    assert_eq!(result.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.saved(FIRST), writer.data);
}

#[test]
fn deleting_a_unique_entry_checks_all_reviewed_fields_but_an_edit_checks_its_own() {
    let (world, small) = small_world();
    let editor = Editor::default();
    editor.open(&world, FIRST, OpenState::Here);
    let access = world.access(&(), Some(&editor));
    let only = Condition {
        field: "EntityID".into(),
        comparison: Comparison::Equals,
        value: "1004".into(),
        ..Condition::default()
    };
    let filter = MassEditFilter { conditions: vec![only], ..enemies() };
    let (found, _) = find(&access, &*filter.filter(None), &sources(&world, Some(&editor)), 0);
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|item| item.entry.name == "c1000_9004"));
    let change = |map: &mut MapFile| set(map, Category::Part, "c1000_9004", "EntityID", Value::U32(77));
    editor.change(FIRST, change);
    let mut map = read(ProjectType::ER, &small);
    change(&mut map);
    let changed = map.to_bytes().unwrap();
    world.save(SECOND, &changed);

    let write = WriteOptions::default();
    let deleted = apply_delete(&access, &found, &write, &());
    assert_eq!((deleted.applied, deleted.stale), (1, 2));
    assert_eq!(deleted.written, [THIRD]);
    assert!(deleted.deletions.is_empty());
    assert_eq!(world.saved(SECOND), changed);

    // A reviewed edit to a different field still has the value it needs to build on.
    let plan = plan(&found, &[step("EntityGroupIDs[7]", Operator::Set, "5")], &mut Random::new());
    let edited = apply_edit(&access, &found, &plan, &write, &());
    assert_eq!((edited.applied, edited.stale, edited.edits.len()), (2, 1, 1));
    assert_eq!(edited.written, [SECOND]);
    let saved = read(ProjectType::ER, &world.saved(SECOND));
    assert_eq!(get(&saved, Category::Part, "c1000_9004", "EntityID"), Value::U32(77));
    assert_eq!(get(&saved, Category::Part, "c1000_9004", "EntityGroupIDs[7]"), Value::U32(5));
}

#[test]
fn a_missing_duplicate_does_not_redirect_a_deletion_to_its_sibling() {
    let game = ProjectType::BB;
    let mut map = read(game, &map_bytes("bb/patrols"));
    for at in 0..5 {
        sb_fields::set(map.parts_mut().entry_mut(at).unwrap(), "PatrolInfoName", Value::Null).unwrap();
    }
    let world = World::new(game, &[(FIRST, &map.to_bytes().unwrap())], &[]);
    let access = world.access(&(), None);
    let filter = MassEditFilter { category: QueryCategory::Events, ..Default::default() };
    let (found, _) = find(&access, &*filter.filter(None), &sources(&world, None), 0);
    let last = found.iter().find(|entry| entry.entry.index == 5).unwrap();
    assert_eq!(last.entry.name, "path");
    // A different duplicate can also occupy the original position, even with the same total count.
    sb_fields::set(map.events_mut().entry_mut(5).unwrap(), "EventID", Value::I32(50001)).unwrap();
    let replaced = map.to_bytes().unwrap();
    world.save(FIRST, &replaced);
    let applied = apply_delete(&access, [last], &WriteOptions::default(), &());
    assert_eq!((applied.applied, applied.stale, applied.written.len()), (0, 1, 0));
    assert!(world.saved(FIRST) == replaced);

    map.events_mut().remove(5);
    let changed = map.to_bytes().unwrap();
    world.save(FIRST, &changed);
    let applied = apply_delete(&access, [last], &WriteOptions::default(), &());
    assert_eq!((applied.applied, applied.stale, applied.written.len()), (0, 1, 0));
    assert!(world.saved(FIRST) == changed);
}

#[test]
fn an_entry_that_moved_is_the_first_with_its_name_and_type() {
    let game = ProjectType::BB;
    let map = map_bytes("bb/patrols");
    let world = World::new(game, &[(FIRST, &map)], &[]);
    let filter = Query { category: QueryCategory::Events, name: "path".into(), ..Default::default() }.filter();
    let (found, _) = find(&world.access(&(), None), &*filter, &sources(&world, None), 0);
    let map = read(game, &map);
    let mut resolver = Resolver::new(&map);
    let mut resolve = |key: EntryKey| resolver.resolve(&key).map(|found| found.index);
    let last = &found.last().unwrap().entry;
    assert_eq!((last.index, last.type_name), (5, "PatrolInfo"));
    assert_eq!(resolve(last.clone()), Some(5));
    assert_eq!(resolve(EntryKey { index: 4, ..last.clone() }), Some(1));
    assert_eq!(resolve(EntryKey { index: 9, ..last.clone() }), Some(1));
    assert_eq!(resolve(EntryKey { index: 4, name: "Path".into(), ..last.clone() }), None);
}

#[test]
fn maps_that_cannot_be_read_again_fail_alone() {
    let (world, _) = small_world();
    let access = world.access(&(), None);
    let (mut found, _) = find(&access, &*enemies().filter(None), &sources(&world, None), 0);
    world.save(FIRST, &[1, 2, 3]);
    fs::remove_file(world.folder.join("project").join(map_path(ProjectType::ER, SECOND))).unwrap();
    let mut unknown = found[0].clone();
    unknown.map = MapInfo { name: "m99_99_99_99".into(), ..(*unknown.map).clone() }.into();
    found.push(unknown);
    let result = apply_delete(&access, &found, &WriteOptions::default(), &());
    let failed: Vec<_> = result.failed.iter().map(|failure| failure.map.as_str()).collect();
    assert_eq!(
        (failed.as_slice(), result.written.as_slice()),
        ([FIRST, SECOND, "m99_99_99_99"].as_slice(), [THIRD.to_owned()].as_slice())
    );
    assert_eq!(result.failed[1].error.message, format!("Map {SECOND} couldn't be read."));
    assert_eq!(result.failed[2].error.message, "Map m99_99_99_99 isn't in the project.");
    assert_eq!((result.applied, result.stale), (5, 0));
}

#[test]
fn a_deletion_takes_each_entry_once() {
    let (world, small) = small_world();
    let editor = Editor::default();
    editor.open(&world, FIRST, OpenState::Here);
    editor.open(&world, THIRD, OpenState::Elsewhere);
    let access = world.access(&(), Some(&editor));
    let (mut found, _) = find(&access, &*enemies().filter(None), &sources(&world, Some(&editor)), 0);
    found.push(found[0].clone());
    let in_file = found.iter().find(|found| found.map.name == SECOND).unwrap().clone();
    found.push(in_file);
    let result = apply_delete(&access, &found, &WriteOptions::default(), &());
    assert_eq!((result.applied, result.stale, result.other_view), (10, 2, 5));
    let entities: Vec<_> = result.deletions.iter().map(|deletion| (deletion.map.as_str(), deletion.entity)).collect();
    assert_eq!(entities, [1001, 1002, 1003, 1004, 1005].map(|id| (FIRST, id)));
    // A field can change while the other map is being written. The editor checks
    // again after it takes the lock, without dropping the unchanged siblings.
    let remaining = || {
        let mut ids = Vec::new();
        assert!(editor.with_entries(FIRST, &mut |entries| {
            ids = result
                .current_deletions(&(), |item| Some(entries.iter().find(|entry| entry.id == item.entity)?.object));
        }));
        ids
    };
    assert_eq!(remaining(), [1001, 1002, 1003, 1004, 1005]);
    editor.change(FIRST, |map| set(map, Category::Part, "c1000_9004", "EntityID", Value::U32(77)));
    assert_eq!(remaining(), [1001, 1002, 1003, 1004]);

    let written = read(ProjectType::ER, &world.saved(SECOND));
    let names =
        |map: &MapFile| sb_maps::read::entries(map.parts()).map(|part| part.name().to_owned()).collect::<Vec<_>>();
    let mut left = names(&read(ProjectType::ER, &small));
    left.retain(|name| !name.starts_with("c100") || name == "c1000_9100");
    assert_eq!(names(&written), left);
    assert!(world.saved(FIRST) == small && world.saved(THIRD) == small);
}

/// The error of deleting an entry of a map with this content, if it is refused. The file then has to be as it was.
fn refused_deletion(game: ProjectType, map: &MapFile, name: &str) -> Option<AppError> {
    let data = map.to_bytes().unwrap();
    let world = World::new(game, &[(FIRST, &data)], &[]);
    let access = world.access(&(), None);
    let (mut found, _) = find(&access, &*MassEditFilter::default().filter(None), &sources(&world, None), 0);
    found.retain(|found| found.entry.name == name);
    found.truncate(1);
    let mut result = apply_delete(&access, &found, &WriteOptions::default(), &());
    assert_eq!(result.applied + result.failed.len(), 1, "{:?}", result.failed);
    assert_eq!(world.saved(FIRST) == data, result.applied == 0);
    result.failed.pop().map(|failure| failure.error)
}

#[test]
fn nothing_refers_to_another_entry_after_a_deletion() {
    let small = read(ProjectType::ER, &fs::read(fixture_path("small.msb")).unwrap());
    let error = refused_deletion(ProjectType::ER, &small, "Way 1").unwrap();
    assert_eq!(error.code, ErrorCode::Refused);
    assert_eq!(error.message, "\"PatrolInfo Patrol\" references \"Way 1\", which does not exist");
    assert_eq!(refused_deletion(ProjectType::ER, &small, "Sound of the 1042"), None);

    // One that only differs by case would take its place
    let mut similar = small.clone();
    similar.regions_mut().entry_mut(0).unwrap().set_name("WAY 1".into());
    let error = refused_deletion(ProjectType::ER, &similar, "Way 1").unwrap();
    assert_eq!(error.message, "\"PatrolInfo Patrol\" references \"Way 1\", which does not exist");
    assert_eq!(refused_deletion(ProjectType::ER, &similar, "WAY 1"), None);

    // Nothing refers to either of these
    let mut unused = small;
    set(&mut unused, Category::Event, "Patrol", "WalkRegionNames[0]", "Way 2");
    unused.regions_mut().entry_mut(0).unwrap().set_name("WAY 1".into());
    assert_eq!(refused_deletion(ProjectType::ER, &unused, "Way 1"), None);
}

/// The names of the patrols that the enemies of a map have, in their order.
fn patrols(map: &MapFile) -> Vec<Option<String>> {
    let name = |part: &dyn MsbEntry| sb_fields::get(part, "PatrolInfoName").unwrap().as_str().map(str::to_owned);
    sb_maps::read::entries(map.parts()).map(name).collect()
}

/// Deletes the events at these positions. Gives the map as it was written, or the error with its details.
fn without_events(game: ProjectType, map: &MapFile, events: &[usize]) -> std::result::Result<MapFile, String> {
    let world = World::new(game, &[(FIRST, &map.to_bytes().unwrap())], &[]);
    let access = world.access(&(), None);
    let filter = MassEditFilter { category: QueryCategory::Events, ..Default::default() };
    let (mut found, _) = find(&access, &*filter.filter(None), &sources(&world, None), 0);
    found.retain(|found| events.contains(&found.entry.index));
    // A second time, so that one is stale
    found.push(found[0].clone());
    let mut result = apply_delete(&access, &found, &WriteOptions::default(), &());
    assert_eq!(result.stale, 1);
    if let Some(failure) = result.failed.pop() {
        assert_eq!((result.applied, result.written.len()), (0, 0));
        return Err(failure.error.details.unwrap());
    }
    assert_eq!(result.applied, events.len());
    Ok(read(game, &world.saved(FIRST)))
}

/// `bb/patrols` has the events Sound "path", and PatrolInfo "path", "path", "PATH", "last" and "path". Its enemies
/// refer to the patrols 1, 2, 3, 4 and 5, one each.
#[test]
fn events_with_the_same_name_stay_told_apart_after_a_deletion() {
    let game = ProjectType::BB;
    let mut map = read(game, &map_bytes("bb/patrols"));
    let names = |names: [&str; 5]| names.map(|name| (!name.is_empty()).then(|| name.to_owned())).to_vec();
    let all = names(["path", "path {2}", "PATH", "last", "path {3}"]);
    assert_eq!(patrols(&map), all);
    // Another type with the name of a patrol is no patrol
    assert_eq!(patrols(&without_events(game, &map, &[0]).unwrap()), all);
    for (event, enemy, name) in
        [(1, "p000", "path"), (2, "p001", "path {2}"), (3, "p002", "PATH"), (5, "p004", "path {3}")]
    {
        let error = format!("\"Enemy enemy {enemy}\" references \"{name}\", which does not exist");
        assert_eq!(without_events(game, &map, &[event]).unwrap_err(), error);
    }

    // The numbers of the others follow when nothing refers to an earlier one
    sb_fields::set(map.parts_mut().entry_mut(0).unwrap(), "PatrolInfoName", Value::Null).unwrap();
    let left = without_events(game, &map, &[1]).unwrap();
    assert_eq!(patrols(&left), names(["", "path", "PATH", "last", "path {2}"]));
    sb_fields::set(map.parts_mut().entry_mut(1).unwrap(), "PatrolInfoName", Value::Null).unwrap();
    let left = without_events(game, &map, &[0, 1, 2]).unwrap();
    assert_eq!(patrols(&left), names(["", "", "PATH", "last", "path"]));

    // The same in another game: a light has the name of the environment that a part refers to
    let map = read(ProjectType::DS1, &map_bytes("ds1/branches"));
    let light = sb_maps::read::entries(map.events()).position(|event| event.kind().name == "Light").unwrap();
    let mut left = map.clone();
    left.events_mut().remove(light);
    assert!(without_events(ProjectType::DS1, &map, &[light]).unwrap() == left);
}

/// A deletion finds the references by the attributes of the fields.
#[test]
fn every_reference_has_an_attribute() {
    let files: BTreeMap<String, FieldFile> = fixture("fields");
    let mut count = 0;
    for (name, file) in files.iter().filter(|(name, _)| name.ends_with("full")) {
        let mut map = read(file.game, &map_bytes(name));
        let mut marked = Vec::new();
        for (_, param) in map.params() {
            for entry in sb_maps::read::entries(param) {
                sb_fields::walk(entry, &mut |_, field, value| {
                    let ty = field.attribute("MSBReference").and_then(|attribute| attribute.arg("ReferenceType"));
                    let is_model = ty.is_none_or(|ty| ty.contains("+Model"));
                    marked.extend(value.as_str().filter(|name| !is_model && !name.is_empty()).map(str::to_owned));
                });
            }
        }
        // Without the names that they have, whatever refers to entries finds none
        for category in Category::ALL {
            for index in 0..category.param(&map).len() {
                category.param_mut(&mut map).entry_mut(index).unwrap().set_name(format!("\u{1}{index}"));
            }
        }
        let mut missing: Vec<_> = map.missing_references().unwrap().into_iter().map(|missing| missing.name).collect();
        marked.sort();
        missing.sort();
        assert_eq!(marked, missing, "{name}");
        count += marked.len();
    }
    assert!(count > 1_000);
}

// ---- Searches of many maps ----

/// Cancels after some checks.
struct CancelAfter(AtomicUsize);

impl Monitor for CancelAfter {
    fn check(&self) -> Result<()> {
        let left = self.0.try_update(Relaxed, Relaxed, |left| left.checked_sub(1));
        left.map(|_| ()).map_err(|_| AppError::cancelled())
    }
}

#[test]
fn a_cancelled_search_has_the_first_of_what_it_would_find() {
    let (world, _) = small_world();
    let access = world.access(&(), None);
    let one = sources(&world, None);
    let many: Vec<_> = (0..20).flat_map(|_| one.clone()).collect();
    let query = Query { category: QueryCategory::Parts, ..Default::default() };
    let all = labels(&find(&access, &*query.filter(), &many, 0).0);
    let first = labels(&find(&access, &*query.filter(), &one, 0).0);
    // The threads don't mix up the maps
    assert_eq!(all.len(), 20 * first.len());
    assert!(all.chunks(first.len()).all(|part| part == first));

    let mut delivered = Vec::new();
    for checks in [0, 1, 7, 30, 90] {
        let mut found = Vec::new();
        let monitor = CancelAfter(checks.into());
        let error = search(&access, &*query.filter(), &many, 0, &monitor, &mut |matched| found.push(matched));
        assert_eq!(error.unwrap_err().code, ErrorCode::Cancelled);
        assert!(all.starts_with(&labels(&found)));
        delivered.push(found.len());
    }
    assert_eq!(delivered[0], 0);
    assert!(delivered.iter().any(|count| *count > 0));

    // Whatever was reached stays, and is said
    let (found, _) = find(&access, &*enemies().filter(None), &one, 0);
    let plan = plan(&found, &[step("EntityID", Operator::Set, "9")], &mut Random::new());
    let result = apply_edit(&access, &found, &plan, &WriteOptions::default(), &CancelAfter(2.into()));
    assert!(result.cancelled);
    assert_eq!((result.written.as_slice(), result.applied), ([FIRST.to_owned(), SECOND.to_owned()].as_slice(), 10));
}

#[test]
fn the_most_matches_are_the_first_ones() {
    let (world, _) = small_world();
    let access = world.access(&(), None);
    let sources = sources(&world, None);
    let filter = Query { name: "way".into(), ..Default::default() }.filter();
    let all = labels(&find(&access, &*filter, &sources, 0).0);
    assert_eq!(all.len(), 6);
    for max in 1..8 {
        let (found, summary) = find(&access, &*filter, &sources, max);
        assert_eq!(labels(&found), all[..max.min(6)]);
        assert_eq!(summary.truncated, max < 6);
    }
}

#[test]
fn games_without_maps_are_refused() {
    let world = World::new(ProjectType::DB, &[], &[]);
    let filter = Query::default().filter();
    let error = search(&world.access(&(), None), &*filter, &[], 0, &(), &mut |_| ()).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn matches_keep_the_fields_that_they_had() {
    let world = World::new(ProjectType::ER, &[(FIRST, &map_bytes("er/full"))], &[]);
    let access = world.access(&(), None);
    let (found, _) = find(&access, &*MassEditFilter::default().filter(None), &sources(&world, None), 0);
    let map = read(ProjectType::ER, &map_bytes("er/full"));
    let mut resolver = Resolver::new(&map);
    for found in &found {
        let kept = found.fields.as_ref().unwrap();
        let fields = fields(resolver.resolve(&found.entry).unwrap().object, &());
        assert_eq!(kept.len(), fields.len());
        for ((info, value), field) in kept.iter().zip(&fields) {
            assert_eq!((&**info, value), (&*field.info, &field.value));
            assert_eq!(kept.get(&info.path), Some((info, value)));
        }
        assert_eq!(kept.get("Nothing"), None);
    }

    // Of two enemies that only differ in the sign of a zero, each keeps its own
    let (world, small) = small_world();
    let mut map = read(ProjectType::ER, &small);
    for (index, x) in [(1, 0.0), (2, -0.0)] {
        let position = Value::Vector3(Vector3 { x, y: 0.0, z: 0.0 });
        sb_fields::set(map.parts_mut().entry_mut(index).unwrap(), "Position", position).unwrap();
    }
    world.save(FIRST, &map.to_bytes().unwrap());
    let (found, _) = find(&world.access(&(), None), &*enemies().filter(None), &sources(&world, None), 2);
    let position = |found: &QueryMatch| value_text(found.fields.as_ref().unwrap().get("Position").unwrap().1);
    assert_eq!([position(&found[0]), position(&found[1])], ["0, 0, 0", "-0, 0, 0"]);
}

#[test]
fn random_numbers_are_drawn_once_for_a_plan() {
    let (world, _) = small_world();
    let access = world.access(&(), None);
    let (found, _) = find(&access, &*enemies().filter(None), &sources(&world, None), 0);
    let steps = [EditStep { value2: "20".into(), ..step("EntityID", Operator::SetRandom, "10") }];
    let drawn = |random: &mut dyn RandomSource| {
        let plan = plan(&found, &steps, random);
        plan.changes.iter().map(|change| change.new_text().parse::<u32>().unwrap()).collect::<Vec<_>>()
    };
    let numbers = drawn(&mut Random::with_seed(1));
    assert_eq!(numbers.len(), 15);
    assert!(numbers.iter().all(|number| (10..=20).contains(number)));
    assert_eq!(numbers, drawn(&mut Random::with_seed(1)));
    assert!(numbers != drawn(&mut Random::with_seed(2)));
    assert!(Random::new().next_f64() != Random::new().next_f64());

    let mut random = Random::with_seed(3);
    let numbers: Vec<_> = (0..10_000).map(|_| random.next_f64()).collect();
    assert!(numbers.iter().all(|number| (0.0..1.0).contains(number)));
    let mean = numbers.iter().sum::<f64>() / 10_000.0;
    assert!((mean - 0.5).abs() < 0.02, "{mean}");
}

/// A filter of another package: it can stop at the first field that it needs.
struct PartNames;

impl QueryFilter for PartNames {
    fn level(&self) -> QueryLevel {
        QueryLevel::Entry
    }

    fn match_map(&self, name: &str, _alias: &str) -> bool {
        name == FIRST
    }

    fn match_entry(&self, entry: &Entry) -> bool {
        entry.category == Category::Event
    }

    fn needs_fields(&self) -> bool {
        true
    }

    fn match_fields(&self, _entry: &Entry, fields: &mut EntryFields) -> Option<String> {
        let mut found = None;
        fields.visit(&mut |field| {
            if field.info().property != "TreasurePartName" {
                return ControlFlow::Continue(());
            }
            found = Some(value_text(&field.value()));
            ControlFlow::Break(())
        });
        found
    }
}

#[test]
fn other_packages_can_bring_their_own_filter() {
    let (world, _) = small_world();
    let (found, _) = find(&world.access(&(), None), &PartNames, &sources(&world, None), 0);
    assert_eq!(labels(&found), [format!("{FIRST} Event 0: Treasure  [Event: Treasure]  AEG001_001_9001")]);
}

// ---- Speed ----

/// `cargo test --release -p sb-maps --test query_core -- --ignored --nocapture speed`
#[test]
#[ignore = "measures, and checks nothing"]
fn speed_with_twenty_thousand_entries() {
    let mut map = read(ProjectType::ER, &fs::read(fixture_path("small.msb")).unwrap());
    let enemy = sb_fields::snapshot(map.parts().entry(1).unwrap());
    let ty = enemy.ty.clone();
    for number in 0..20_000_u32 {
        let mut enemy = enemy.clone();
        enemy.fields[ty.position("Name").unwrap()] = format!("c1000_{number}").as_str().into();
        enemy.fields[ty.position("EntityID").unwrap()] = Value::U32(number);
        enemy.fields[ty.position("Position").unwrap()] = Vector3 { x: number as f32 * 0.37, y: 1.5, z: 3.0 }.into();
        let at = map.parts().len();
        map.parts_mut().insert(at, &enemy).unwrap();
    }
    let data = map.to_bytes().unwrap();
    let world = World::new(ProjectType::ER, &[(FIRST, &data)], &[]);
    let editor = Editor::default();
    editor.open(&world, FIRST, OpenState::Here);
    let access = world.access(&(), Some(&editor));
    let open = open_sources(&editor);
    let count = fields(map.parts().entry(1).unwrap(), &()).len();
    println!("{} bytes, {count} fields in each entry", data.len());

    let time = |what: &str, run: &mut dyn FnMut() -> usize| {
        let start = std::time::Instant::now();
        let found = run();
        println!("{what}: {found} in {:?}", start.elapsed());
    };
    time("read the file", &mut || read(ProjectType::ER, &data).parts().len());
    let field = |field: &str, value: &str| Query { field: field.into(), value: value.into(), ..Default::default() };
    let queries = [
        ("entries by name", Query { name: "c1000_123".into(), ..Default::default() }),
        ("a field by name", field("EntityID", "")),
        ("a field by name and value", Query { exact: true, ..field("EntityID", "77") }),
        ("text in any field", field("", "1234")),
        ("a number in any field", Query { exact: true, ..field("", "77") }),
        ("greater in any field", Query { comparison: Comparison::Greater, ..field("", "1000000000") }),
    ];
    for (what, query) in queries {
        time(what, &mut || find(&access, &*query.filter(), &open, 0).0.len());
    }
    let mut found = Vec::new();
    time("mass edit find", &mut || {
        found = find(&access, &*enemies().filter(None), &open, 0).0;
        found.len()
    });
    let steps = [step("EntityID", Operator::Add, "1"), step("Position", Operator::Add, "1")];
    time("fields of the matches", &mut || matched_fields(&found).len());
    let mut planned = Plan::default();
    time("plan", &mut || {
        planned = plan(&found, &steps, &mut Random::new());
        planned.changes.len()
    });
    let write = WriteOptions::default();
    time("edit the open map", &mut || apply_edit(&access, &found, &planned, &write, &()).applied);
    editor.close(FIRST);
    time("edit the file", &mut || apply_edit(&access, &found, &planned, &write, &()).applied);
    time("delete every second from the file", &mut || {
        apply_delete(&access, found.iter().step_by(2), &write, &()).applied
    });
}
