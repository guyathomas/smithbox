//! Compares with fixtures written by the C# library (tauri/parity, ParamsFixtures), and reads the paramdefs and TDFs
//! that ship with Smithbox.

use sb_io::SoulsFile;
use sb_params::{
    format_f32, format_f64, param, param_util, CellParam, DefType, DetachedRow, EditFlags, Field, FormatFlags1,
    FormatFlags2, Layout, Param, ParamDef, ParamTdf, Value,
};
use serde_json::Value as Json;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

const LATEST: u64 = u64::MAX;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn text_fixture(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

fn json_fixture(name: &str) -> Json {
    serde_json::from_slice(&fixture(name)).unwrap()
}

fn asset(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn hex(text: &Json) -> Vec<u8> {
    let text = text.as_str().unwrap();
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// 64-bit FNV-1a; "error" where C# threw.
fn hash(data: Option<impl AsRef<[u8]>>) -> String {
    data.map_or("error".into(), |data| {
        let hash = data
            .as_ref()
            .iter()
            .fold(0xCBF29CE484222325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
        format!("{hash:016x}")
    })
}

/// The fixtures are written with \n on every system.
fn unix_lines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::I8(_) => "SByte",
        Value::U8(_) => "Byte",
        Value::I16(_) => "Int16",
        Value::U16(_) => "UInt16",
        Value::I32(_) => "Int32",
        Value::U32(_) => "UInt32",
        Value::F32(_) => "Single",
        Value::F64(_) => "Double",
        Value::Bytes(_) => "Byte[]",
        Value::Text(_) => "String",
    }
}

fn describe(value: Option<&Value>) -> String {
    value.map_or("null".into(), |v| format!("{}:{v}", type_name(v)))
}

fn describe_def(def: &ParamDef) -> String {
    let title = |b: bool| if b { "True" } else { "False" };
    let mut text = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        def.param_type,
        def.data_version,
        title(def.big_endian),
        title(def.unicode),
        def.format_version,
        title(def.version_aware),
        def.row_size()
    );
    let or_null = |text: &Option<String>| text.clone().unwrap_or("null".into());
    for f in &def.fields {
        let columns = [
            f.internal_name.clone(),
            f.display_type.to_string(),
            f.bit_size.to_string(),
            f.array_length.to_string(),
            f.display_name.clone(),
            f.internal_type.clone(),
            or_null(&f.description),
            f.display_format.clone(),
            f.edit_flags.to_string(),
            describe(f.default.as_ref()),
            describe(f.minimum.as_ref()),
            describe(f.maximum.as_ref()),
            describe(f.increment.as_ref()),
            f.sort_id.to_string(),
            or_null(&f.unk_b8),
            or_null(&f.unk_c0),
            or_null(&f.unk_c8),
            f.first_regulation_version.to_string(),
            f.removed_regulation_version.to_string(),
        ];
        text += &columns.join("\t");
        text.push('\n');
    }
    text
}

fn describe_layout(def: &Arc<ParamDef>, version: u64) -> String {
    let Ok(mut param) = Param::from_paramdef(def.clone(), false, version) else { return "error\n".into() };
    let mut text = format!("{}\n", param.row_size().unwrap());
    let row = param.new_row(0, None);
    param.add_row(row).unwrap();
    for column in param.columns() {
        writeln!(
            text,
            "{}\t{}\t{}\t{}\t{}",
            param.field(column).unwrap().internal_name,
            column.byte_offset(),
            column.bit_offset(),
            if column.is_bit_field() { "True" } else { "False" },
            type_name(&param.value(0, column).unwrap())
        )
        .unwrap();
    }
    text
}

fn describe_param(param: &Param) -> String {
    let mut text = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        param.param_type.as_deref().unwrap_or("null"),
        if param.big_endian { "True" } else { "False" },
        param.format_2d.0,
        param.format_2e.0,
        param.paramdef_format_version,
        param.unk06,
        param.paramdef_data_version,
        param.row_size().unwrap()
    );
    for (i, row) in param.rows().iter().enumerate() {
        write!(text, "{}\t{}", row.id, row.name.as_deref().unwrap_or("null")).unwrap();
        for column in param.columns() {
            write!(text, "\t{}", describe(Some(&param.value(i, column).unwrap()))).unwrap();
        }
        text.push('\n');
    }
    text
}

fn describe_cells(param: &CellParam) -> String {
    let mut text = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        param.param_type.as_deref().unwrap_or("null"),
        if param.big_endian { "True" } else { "False" },
        param.format_2d.0,
        param.format_2e.0,
        param.paramdef_format_version,
        param.unk06,
        param.paramdef_data_version,
        param.detected_size()
    );
    for row in &param.rows {
        write!(text, "{}\t{}", row.id, row.name.as_deref().unwrap_or("null")).unwrap();
        for cell in &row.cells {
            write!(text, "\t{}", describe(Some(cell.value()))).unwrap();
        }
        text.push('\n');
    }
    text
}

fn sample_def(name: &str, version_aware: bool) -> Arc<ParamDef> {
    Arc::new(ParamDef::from_xml(&fixture(name), version_aware).unwrap())
}

fn check(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} differ, e.g.\n{}", wrong.len(), wrong[..wrong.len().min(10)].join("\n"));
}

// ---- .NET text conversions ----

#[test]
fn floats_are_formatted_as_in_dotnet() {
    let mut wrong = Vec::new();
    for line in text_fixture("singles.txt").lines() {
        let (bits, expected) = line.split_once(' ').unwrap();
        let value = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
        if format_f32(value) != expected {
            wrong.push(format!("{bits}: {expected} in .NET, {} here", format_f32(value)));
        }
    }
    for line in text_fixture("doubles.txt").lines() {
        let (bits, expected) = line.split_once(' ').unwrap();
        let value = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
        if format_f64(value) != expected {
            wrong.push(format!("{bits}: {expected} in .NET, {} here", format_f64(value)));
        }
    }
    check(wrong);
}

#[test]
fn numbers_are_parsed_as_in_dotnet() {
    let mut wrong = Vec::new();
    for case in json_fixture("parse.json").as_array().unwrap() {
        let text = case["Text"].as_str().unwrap();
        let value = Value::Text(text.into());
        let bits32 = |v: f32| format!("{:08X}", if v.is_nan() { 0x7FC00000 } else { v.to_bits() });
        let bits64 = |v: f64| format!("{:016X}", if v.is_nan() { 0x7FF8000000000000 } else { v.to_bits() });
        // The fields of the XML with this version are the only ones with u64s
        let xml = format!(
            "<PARAMDEF><ParamType/><DataVersion>0</DataVersion><BigEndian>true</BigEndian><Unicode>true</Unicode>\
             <FormatVersion>0</FormatVersion><Fields><Field Def=\"u8 a\" FirstVersion=\"{}\"/></Fields></PARAMDEF>",
            text.replace('\0', "").replace('\r', "&#13;").replace('\n', "&#10;").replace('\t', "&#9;")
        );
        let version = ParamDef::from_xml(xml.as_bytes(), true).map(|d| d.fields[0].first_regulation_version);
        for (name, actual) in [
            ("SByte", value.to_i8().map(Json::from)),
            ("Byte", value.to_u8().map(Json::from)),
            ("Int16", value.to_i16().map(Json::from)),
            ("UInt16", value.to_u16().map(Json::from)),
            ("Int32", value.to_i32().map(Json::from)),
            ("UInt32", value.to_u32().map(Json::from)),
            ("UInt64", version.map(Json::from)),
            ("Single", value.to_f32().map(|v| bits32(v).into())),
            ("Double", value.to_f64().map(|v| bits64(v).into())),
        ] {
            // XML can't hold the null characters
            if name == "UInt64" && text.contains('\0') {
                continue;
            }
            let actual = actual.unwrap_or(Json::Null);
            if actual != case[name] {
                wrong.push(format!("{text:?} as {name}: {} in .NET, {actual} here", case[name]));
            }
        }
    }
    check(wrong);
}

#[test]
fn field_names_allow_the_same_characters() {
    let ranges: Vec<(u32, u32)> = text_fixture("word_characters.txt")
        .lines()
        .map(|line| {
            let (first, last) = line.split_once(' ').unwrap();
            (u32::from_str_radix(first, 16).unwrap(), u32::from_str_radix(last, 16).unwrap())
        })
        .collect();
    let mut wrong = Vec::new();
    // Characters are tested in one def per block of 64, and one by one only where the block says no
    let allowed = |names: String| {
        let xml = format!(
            "<PARAMDEF><ParamType/><DataVersion>0</DataVersion><BigEndian>true</BigEndian><Unicode>true</Unicode>\
             <FormatVersion>0</FormatVersion><Fields>{names}</Fields></PARAMDEF>"
        );
        ParamDef::from_xml(xml.as_bytes(), false).is_ok()
    };
    for block in (0x80..0x10000u32).collect::<Vec<_>>().chunks(64) {
        let chars: Vec<char> = block.iter().filter_map(|&c| char::from_u32(c)).collect();
        let expected = |c: char| ranges.iter().any(|&(first, last)| (first..=last).contains(&u32::from(c)));
        if chars.iter().all(|&c| expected(c))
            && allowed(chars.iter().map(|c| format!("<Field Def=\"u8 a{c}\"/>")).collect())
        {
            continue;
        }
        for c in chars {
            if allowed(format!("<Field Def=\"u8 a{c}b\"/>")) != expected(c) {
                wrong.push(format!("U+{:04X}: {} in .NET", u32::from(c), expected(c)));
            }
        }
    }
    check(wrong);
}

// ---- ParamUtil ----

/// The value a fixture describes as "Type:text".
fn parse_described(json: &Json) -> Option<Value> {
    let text = json.as_str().unwrap();
    let (name, text) = text.split_once(':')?;
    let value = Value::Text(text.into());
    Some(match name {
        "SByte" => Value::I8(value.to_i8().unwrap()),
        "Byte" => Value::U8(value.to_u8().unwrap()),
        "Int16" => Value::I16(value.to_i16().unwrap()),
        "UInt16" => Value::U16(value.to_u16().unwrap()),
        "Int32" => Value::I32(value.to_i32().unwrap()),
        "UInt32" => Value::U32(value.to_u32().unwrap()),
        "Single" => Value::F32(value.to_f32().unwrap()),
        "Double" => Value::F64(value.to_f64().unwrap()),
        "String" => value,
        _ => panic!("{name}"),
    })
}

fn described(value: Option<Value>) -> Json {
    describe(value.as_ref()).into()
}

#[test]
fn param_util_matches() {
    let json = json_fixture("param_util.json");
    for (display_type, expected) in DefType::ALL.into_iter().zip(json["Types"].as_array().unwrap()) {
        assert_eq!(display_type.name(), expected["Type"]);
        assert_eq!(param_util::default_format(display_type), expected["Format"]);
        assert_eq!(param_util::default_edit_flags(display_type).to_string(), expected["EditFlags"]);
        assert_eq!(param_util::is_array_type(display_type), expected["Array"]);
        assert_eq!(param_util::is_bit_type(display_type), expected["Bit"]);
        assert_eq!(param_util::is_signed_bit_type(display_type), expected["SignedBit"]);
        assert_eq!(param_util::value_size(display_type), expected["Size"]);
        assert_eq!(param_util::bit_limit(display_type).unwrap_or(0), expected["BitLimit"]);
        for (variable, name) in [(false, "Fixed"), (true, "Variable")] {
            let actual = [
                param_util::default_default(variable, display_type),
                param_util::default_minimum(variable, display_type),
                param_util::default_maximum(variable, display_type),
                param_util::default_increment(variable, display_type),
            ];
            assert_eq!(Json::from(actual.map(described).to_vec()), expected[name], "{display_type} {name}");
        }
    }

    for case in json["EditFlags"].as_array().unwrap() {
        let actual = EditFlags::parse(case["Text"].as_str().unwrap()).map_or(Json::Null, |f| f.to_string().into());
        assert_eq!(actual, case["Value"], "{case}");
    }
    for case in json["DefTypes"].as_array().unwrap() {
        let actual = DefType::parse(case["Text"].as_str().unwrap()).map_or(Json::Null, |t| t.name().into());
        assert_eq!(actual, case["Value"], "{case}");
    }
}

#[test]
fn values_convert_as_in_dotnet() {
    let mut wrong = Vec::new();
    let def = ParamDef::default();
    for case in json_fixture("param_util.json")["Conversions"].as_array().unwrap() {
        let value = parse_described(&case["Value"]);
        for (i, display_type) in DefType::ALL.into_iter().enumerate() {
            // Cells don't take null, which isn't a value here at all
            if let Some(value) = &value {
                let actual = value.convert(display_type, true).map_or(Json::Null, |v| described(Some(v)));
                if actual != case["Cell"][i] {
                    wrong.push(format!("{} as {display_type}: {} in C#, {actual}", case["Value"], case["Cell"][i]));
                }
            }

            let mut field = Field::new(&def, display_type, "x");
            field.default = value.clone();
            field.array_length = 2;
            let actual = param_util::convert_default_value(&field).map_or(Json::Null, |v| described(Some(v)));
            if actual != case["Default"][i] {
                wrong.push(format!("Default {} of {display_type}: {}, {actual}", case["Value"], case["Default"][i]));
            }
        }
    }
    check(wrong);
}

// ---- Paramdefs ----

fn write_xml(def: &ParamDef, version: i32, include_offsets: bool) -> Option<String> {
    def.to_xml(version, include_offsets).ok().map(|xml| unix_lines(&String::from_utf8(xml).unwrap()))
}

#[test]
fn every_shipped_paramdef_matches() {
    let digest = text_fixture("defs.tsv");
    let mut lines = digest.lines();
    let names: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let mut files = 0;
    let mut wrong = Vec::new();
    for (index, line) in lines.enumerate() {
        let expected: Vec<&str> = line.split('\t').collect();
        let xml = asset(expected[0]);
        let mut latest = ParamDef::from_xml(&xml, false).unwrap_or_else(|e| panic!("{}: {e}", expected[0]));
        let aware = Arc::new(ParamDef::from_xml(&xml, true).unwrap());

        let mut versions: Vec<u64> = aware
            .fields
            .iter()
            .flat_map(|f| [f.first_regulation_version, f.removed_regulation_version])
            .chain([LATEST])
            .collect();
        versions.sort();
        versions.dedup();
        let layouts: String = versions.iter().map(|&v| format!("{v}\n{}", describe_layout(&aware, v))).collect();

        let filtered: String = versions
            .iter()
            .map(|&v| {
                let def = aware.filtered_for_regulation_version(v).unwrap();
                format!("{v}\n{}{}\n", describe_def(&def), hash(def.to_bytes().ok()))
            })
            .collect();

        let default_row: Option<String> = latest
            .fields
            .iter()
            .map(|f| param_util::convert_default_value(f).ok().map(|v| describe(Some(&v)) + "\n"))
            .collect();
        let default_cells = sb_params::cell_param::CellRow::new(1, None, &Arc::new(latest.clone()));
        assert_eq!(default_cells.is_ok(), default_row.is_some());

        let mut actual = vec![
            expected[0].to_string(),
            aware.fields.len().to_string(),
            Layout::of(&aware, LATEST).map_or("error".into(), |l| l.row_size.to_string()),
            hash(Some(describe_def(&latest))),
            hash(Some(describe_def(&aware))),
            hash(Some(layouts)),
            hash(Some(filtered)),
            hash(default_row),
            hash(write_xml(&aware, 3, true).and_then(|xml| Some(xml + &write_xml(&aware, 0, false)?))),
        ];

        latest.format_version = expected[9].parse().unwrap();
        latest.big_endian = index % 3 == 0;
        latest.unicode = index % 5 != 0;
        let binary = latest.to_bytes().ok();
        actual.push(expected[9].to_string());
        actual.push(hash(binary.as_ref()));
        actual.push(hash(binary.and_then(|b| ParamDef::from_bytes(&b).ok()).map(|def| describe_def(&def))));

        for i in 0..expected.len() {
            if actual[i] != expected[i] {
                wrong.push(format!("{} {}: {}, {}", expected[0], names[i], expected[i], actual[i]));
            }
        }
        files += 1;
    }
    check(wrong);

    // A paramdef added since the fixtures were written has to be in them too
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM");
    let shipped: usize = std::fs::read_dir(assets)
        .unwrap()
        .filter_map(|game| std::fs::read_dir(game.unwrap().path().join("Defs")).ok())
        .map(|defs| defs.filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "xml")).count())
        .sum();
    assert_eq!(files, shipped);
}

#[test]
fn xml_cases_match() {
    let mut wrong = Vec::new();
    for case in json_fixture("xml_cases.json").as_array().unwrap() {
        let xml = case["Xml"].as_str().unwrap();
        let latest = ParamDef::from_xml(xml.as_bytes(), false).ok();
        let aware = ParamDef::from_xml(xml.as_bytes(), true).ok();
        for (name, actual) in [
            ("Latest", latest.as_ref().map(describe_def)),
            ("Aware", aware.as_ref().map(describe_def)),
            ("Written", aware.as_ref().and_then(|def| write_xml(def, 3, true))),
            ("WrittenOld", latest.as_ref().and_then(|def| write_xml(def, 0, false))),
        ] {
            let actual = actual.map_or(Json::Null, Json::from);
            // .NET keeps the kind of line break a description has, against the XML standard. Neither writes it back.
            let expected = match case[name].as_str() {
                Some(text) if xml.contains('\r') => text.replace("\r\n", "\n").replace('\r', "\n").into(),
                _ => case[name].clone(),
            };
            if actual != expected {
                wrong.push(format!("{xml:?} {name}:\n{expected}\n{actual}"));
            }
        }
    }
    check(wrong);
}

#[test]
fn unusual_values_are_written_as_xml() {
    let expected = json_fixture("xml_write.json");
    let mut actual = Vec::new();
    for format_version in [202, 203] {
        let mut def = ParamDef { format_version: 202, ..ParamDef::default() };
        let mut a = Field::new(&def, DefType::U8, "a");
        a.display_name = String::new();
        a.internal_type = String::new();
        a.display_format = String::new();
        a.description = Some(String::new());
        a.edit_flags = EditFlags(10);
        let mut b = Field::new(&def, DefType::S32, "b<&>\"'\t\r\n");
        b.display_name = "b<&>\"'\t\r\n\r \n".into();
        b.default = Some(Value::F64(1.25));
        b.minimum = None;
        b.maximum = Some(Value::I32(3));
        b.increment = Some(Value::F32(f32::NAN));
        let mut c = Field::new(&def, DefType::F32, "c");
        c.display_name = "bad\u{1}".into();
        for field in [a, b, c] {
            def.fields = vec![field];
            def.format_version = format_version;
            actual.push(write_xml(&def, 3, true).map_or(Json::Null, Json::from));
        }
    }
    assert_eq!(Json::from(actual), expected);
}

#[test]
fn xml_may_be_utf16() {
    let text = String::from_utf8(fixture("sample.xml")).unwrap().replace("utf-8", "utf-16");
    let expected = ParamDef::from_xml(&fixture("sample.xml"), true).unwrap();
    for (big_endian, mark) in [(false, [0xFF, 0xFE]), (true, [0xFE, 0xFF])] {
        let mut data = mark.to_vec();
        data.extend(sb_io::encoding::encode_utf16(&text, big_endian));
        assert_eq!(ParamDef::from_xml(&data, true).unwrap(), expected);
    }
}

const FORMAT_VERSIONS: [i16; 8] = [101, 102, 103, 104, 106, 201, 202, 203];

#[test]
fn binary_paramdefs_match() {
    for version in FORMAT_VERSIONS {
        for order in ["le", "be"] {
            let name = format!("paramdefs/{version}_{order}");
            let data = fixture(&format!("{name}.paramdef"));
            let def = ParamDef::from_bytes(&data).unwrap();
            let written = def.to_bytes().unwrap();
            let actual = format!("{}{}\n", describe_def(&def), hash(Some(&written)));
            assert_eq!(actual, text_fixture(&format!("{name}.txt")), "{name}");
            // From 201 on, the sample has a text used in two encodings, which C# doesn't read back as it was
            assert_eq!(written == data, version < 200, "{name}");
        }
    }
    let empty = fixture("paramdefs/empty.paramdef");
    let def = ParamDef::from_bytes(&empty).unwrap();
    assert_eq!((def.param_type.as_str(), def.fields.len()), ("EMPTY", 0));
    assert_eq!(def.to_bytes().unwrap(), empty);
}

#[test]
fn version_aware_paramdefs_are_filtered_before_writing() {
    let def = ParamDef::from_xml(&asset("ER/Defs/GameSystemCommonParam.xml"), true).unwrap();
    assert!(def.to_bytes().is_err());
    let filtered = def.filtered_for_regulation_version(LATEST).unwrap();
    assert!(filtered.fields.len() < def.fields.len());
    assert_eq!(filtered.row_size(), i64::from(Layout::of(&def, LATEST).unwrap().row_size));
    assert!(filtered.to_bytes().is_ok());
    assert!(filtered.filtered_for_regulation_version(LATEST).is_err());
}

// ---- TDFs ----

fn describe_tdf(tdf: &ParamTdf) -> String {
    let entries = tdf.entries.iter().map(|e| format!("{e}\t{}\n", type_name(&e.value)));
    format!("{tdf}\n{}", entries.collect::<String>())
}

#[test]
fn every_shipped_tdf_matches() {
    let mut wrong = Vec::new();
    for line in text_fixture("tdfs.tsv").lines().skip(1) {
        let expected: Vec<&str> = line.split('\t').collect();
        let tdf = ParamTdf::from_text(&sb_io::encoding::decode_shift_jis(&asset(expected[0]))).ok();
        let actual = [
            expected[0].to_string(),
            tdf.as_ref().map_or("error".into(), |t| t.entries.len().to_string()),
            hash(tdf.as_ref().map(describe_tdf)),
            hash(tdf.as_ref().map(|t| unix_lines(&t.to_text()))),
        ];
        if actual[..] != expected[..] {
            wrong.push(format!("{expected:?}\n{actual:?}"));
        }
    }
    check(wrong);
}

#[test]
fn tdf_cases_match() {
    for case in json_fixture("tdf_cases.json").as_array().unwrap() {
        let tdf = ParamTdf::from_text(case["Text"].as_str().unwrap()).ok();
        assert_eq!(tdf.as_ref().map_or(Json::Null, |t| describe_tdf(t).into()), case["Read"], "{case}");
        assert_eq!(tdf.as_ref().map_or(Json::Null, |t| unix_lines(&t.to_text()).into()), case["Written"], "{case}");
    }
}

#[test]
fn tdf_entries_are_found_by_name_and_value() {
    let tdf = ParamTdf::from_text("\"T\"\n\"u8\"\n\"a\",\"1\"\n,\"2\"\n\"b\",\"3\"\n").unwrap();
    assert_eq!(tdf.value("b"), Some(&Value::U8(3)));
    assert_eq!(tdf.value("c"), None);
    assert_eq!(tdf.name_of(&Value::U8(1)), Some("a"));
    assert_eq!(tdf.name_of(&Value::U8(2)), None);
}

// ---- Params ----

#[test]
fn every_header_format_round_trips() {
    let def = sample_def("sample.xml", true);
    let latest = sample_def("sample.xml", false);
    for (i, case) in json_fixture("formats.json").as_array().unwrap().iter().enumerate() {
        let data = hex(&case["Data"]);
        let mut param = Param::from_bytes(&data).unwrap();
        assert!(param.to_bytes().is_err(), "a param needs a paramdef to be written");

        let applied = param.apply_paramdef(def.clone(), LATEST);
        let written = applied.ok().and_then(|()| param.to_bytes().ok());
        match case["Written"].as_str() {
            None => assert!(written.is_none(), "{i}"),
            Some("same") => assert!(written.unwrap() == data, "{i}"),
            Some(_) => assert_eq!(written.unwrap(), hex(&case["Written"]), "{i}"),
        }
        assert_eq!(describe_param(&param), case["Read"], "{i}");

        let mut cells = CellParam::from_bytes(&data).unwrap();
        cells.apply_paramdef(&latest, LATEST).unwrap();
        assert_eq!(describe_cells(&cells), case["CellsRead"], "{i}");
        assert_eq!(hash(cells.to_bytes().ok()), case["CellsWritten"].as_str().unwrap_or("error"), "{i}");
    }
}

/// The empty params of C# can't have a paramdef applied once read, so they are made from scratch here.
#[test]
fn new_empty_params_match() {
    let def = sample_def("sample.xml", true);
    for case in json_fixture("formats.json").as_array().unwrap() {
        let data = hex(&case["Data"]);
        let read = Param::from_bytes(&data).unwrap();
        if !read.rows().is_empty() {
            continue;
        }
        let mut param = Param::from_paramdef(def.clone(), read.big_endian, LATEST).unwrap();
        param.format_2d = read.format_2d;
        param.format_2e = read.format_2e;
        param.paramdef_format_version = read.paramdef_format_version;
        param.unk06 = read.unk06;
        assert_eq!(param.to_bytes().unwrap(), data);
    }
}

#[test]
fn real_params_are_edited_as_in_andre() {
    let mut files = 0;
    for entry in std::fs::read_dir(fixture_path("params")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            continue;
        }
        files += 1;
        let name = format!("params/{}", path.file_stem().unwrap().to_str().unwrap());
        let json = json_fixture(&format!("{name}.json"));
        let data = fixture(&format!("{name}.param"));
        let xml = asset(json["Def"].as_str().unwrap());

        let mut param = Param::from_bytes(&data).unwrap();
        param.apply_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), LATEST).unwrap();
        assert_eq!(param.row_size().unwrap(), json["RowSize"], "{name}");
        assert_eq!(param.to_bytes().unwrap(), data, "{name}");

        let columns = param.columns().to_vec();
        for (row, expected) in json["Values"].as_array().unwrap().iter().enumerate() {
            let values: Vec<String> = columns.iter().map(|c| param.value(row, c).unwrap().to_string()).collect();
            assert_eq!(values.join("\t"), *expected, "{name} row {row}");
        }

        for edit in json["Edits"].as_array().unwrap() {
            let mut parts = edit.as_str().unwrap().splitn(3, '\t');
            let mut index = || parts.next().unwrap().parse::<usize>().unwrap();
            let (row, column) = (index(), &columns[index()]);
            let value = column.parse_value(parts.next().unwrap()).unwrap();
            param.set_value(row, column, &value).unwrap();
        }
        assert_eq!(hash(param.to_bytes().ok()), json["Edited"], "{name} edited");

        // The same changes as in the generator
        param.remove_row_at(1).unwrap();
        param.insert_row(0, param.new_row(-1, Some("new".into()))).unwrap();
        let copy = DetachedRow { id: 777, ..param.copy_row(2).unwrap() };
        param.add_row(copy).unwrap();
        param.row_mut(3).unwrap().name = None;
        let order: Vec<usize> = (0..param.rows().len()).rev().collect();
        param.set_row_order(&order).unwrap();
        let rearranged = param.to_bytes().unwrap();
        assert_eq!(hash(Some(&rearranged)), json["Rearranged"], "{name} rearranged");

        let mut cells = CellParam::from_bytes(&rearranged).unwrap();
        cells.apply_paramdef(&Arc::new(ParamDef::from_xml(&xml, false).unwrap()), LATEST).unwrap();
        assert_eq!(hash(Some(describe_cells(&cells))), json["Cells"]["Read"], "{name} cells");
        assert_eq!(hash(cells.to_bytes().ok()), json["Cells"]["Written"], "{name} cells");
    }
    assert_eq!(files, 13);
}

#[test]
fn rows_are_copied_between_regulation_versions() {
    for case in json_fixture("versions.json").as_array().unwrap() {
        let def = Arc::new(ParamDef::from_xml(&asset(case["Def"].as_str().unwrap()), true).unwrap());
        let version = |name: &str| case[name].as_str().unwrap().parse().unwrap();
        let mut from = Param::from_paramdef(def.clone(), false, version("From")).unwrap();
        let mut to = Param::from_paramdef(def, false, version("To")).unwrap();
        from.add_row(from.new_row(1, Some("row".into()))).unwrap();
        from.set_row_data(0, &hex(&case["Row"])).unwrap();

        let row = from.copy_row(0).unwrap();
        assert!(to.add_row(row.clone()).is_err(), "the rows have different sizes");
        to.add_row(row.resized(to.row_size().unwrap())).unwrap();
        assert_eq!(to.to_bytes().unwrap(), hex(&case["Data"]), "{}", case["Def"]);
    }
}

#[test]
fn demons_souls_names_match() {
    let def = sample_def("sample.xml", true);
    for (i, case) in json_fixture("legacy_names.json").as_array().unwrap().iter().enumerate() {
        let written = Param::from_bytes(&hex(&case["Data"])).ok().and_then(|mut param| {
            param.apply_paramdef(def.clone(), LATEST).ok()?;
            param.add_row(param.new_row(5, Some("new".into()))).unwrap();
            param.to_bytes().ok()
        });
        assert_eq!(written.is_some(), !case["Written"].is_null(), "{i}");
        if let Some(written) = written {
            assert_eq!(written, hex(&case["Written"]), "{i}");
        }
    }
}

/// The layout belongs to the file, not to params made from it, as in C#.
#[test]
fn new_params_have_the_usual_name_layout() {
    let def = sample_def("sample.xml", true);
    let cases = json_fixture("legacy_names.json");
    let case = cases.as_array().unwrap().iter().find(|case| !case["Written"].is_null()).unwrap();
    let data = hex(&case["Data"]);
    let mut source = Param::from_bytes(&data).unwrap();
    source.apply_paramdef(def.clone(), LATEST).unwrap();
    let mut usual = Param::from_paramdef(def, true, LATEST).unwrap();
    let mut copy = Param::new_like(&source);
    for i in 0..source.rows().len() {
        copy.add_row(source.copy_row(i).unwrap()).unwrap();
        usual.add_row(source.copy_row(i).unwrap()).unwrap();
    }
    assert_eq!(copy.to_bytes().unwrap(), usual.to_bytes().unwrap());
    assert_ne!(copy.to_bytes().unwrap(), data);
}

#[test]
fn rows_of_old_sizes_are_repaired() {
    let mut def = ParamDef { data_version: 6, format_version: 203, ..ParamDef::default() };
    def.param_type = "SOUND_CUTSCENE_PARAM_ST".into();
    def.fields.push(Field::new(&def, DefType::Dummy8, "data"));

    def.fields[0].array_length = 36;
    let mut param = Param::from_bytes(&fixture("sound_cutscene.param")).unwrap();
    assert!(!param.expand_row_size(32, 48).unwrap());
    param.apply_paramdef(Arc::new(def.clone()), LATEST).unwrap();
    assert_eq!(param.to_bytes().unwrap(), fixture("sound_cutscene_repaired.param"));

    def.fields[0].array_length = 40;
    let mut param = Param::from_bytes(&fixture("sound_cutscene.param")).unwrap();
    assert!(param.expand_row_size(36, 40).unwrap());
    param.apply_paramdef(Arc::new(def), LATEST).unwrap();
    assert_eq!(param.to_bytes().unwrap(), fixture("sound_cutscene_expanded.param"));
}

#[test]
fn signed_bit_fields_match() {
    let json = json_fixture("signed.json");
    let def = sample_def("signed.xml", true);

    let mut param = Param::from_bytes(&hex(&json["Data"])).unwrap();
    param.apply_paramdef(def.clone(), LATEST).unwrap();
    // Unnamed rows were written with an empty name
    let read_back = |json: &Json| json.as_str().unwrap().replace("\tnull\t", "\t\t");
    assert_eq!(describe_param(&param), read_back(&json["Values"]));
    assert_eq!(param.to_bytes().unwrap(), hex(&json["Data"]));
    for edit in json["Edits"].as_array().unwrap() {
        let (column, value) = edit.as_str().unwrap().split_once('\t').unwrap();
        let column = param.columns()[column.parse::<usize>().unwrap()];
        param.set_value(0, &column, &column.parse_value(value).unwrap()).unwrap();
    }
    assert_eq!(param.to_bytes().unwrap(), hex(&json["Edited"]));
    assert_eq!(describe_param(&param), read_back(&json["EditedValues"]));

    let mut cells = CellParam::from_bytes(&hex(&json["CellsData"])).unwrap();
    cells.apply_paramdef(&def, LATEST).unwrap();
    assert_eq!(describe_cells(&cells), json["CellsRead"]);
    assert_eq!(cells.to_bytes().unwrap(), hex(&json["CellsData"]));

    // From the values rather than the file
    let mut cells = CellParam::new();
    cells.param_type = Some("SIGNED_PARAM_ST".into());
    cells.apply_paramdef(&def, LATEST).unwrap();
    let before = json["CellsBefore"].as_str().unwrap();
    for line in before.lines().skip(1) {
        let mut parts = line.split('\t');
        let id = parts.next().unwrap().parse().unwrap();
        let name = Some(parts.next().unwrap()).filter(|n| *n != "null").map(String::from);
        let mut row = sb_params::cell_param::CellRow::new(id, name, &def).unwrap();
        for (cell, value) in row.cells.iter_mut().zip(parts) {
            cell.set_value(&parse_described(&value.into()).unwrap()).unwrap();
        }
        cells.rows.push(row);
    }
    assert_eq!(cells.to_bytes().unwrap(), hex(&json["CellsData"]));
}

#[test]
fn placeholder_paramdefs_match() {
    for case in json_fixture("placeholders.json").as_array().unwrap() {
        let size = case["Size"].as_u64().unwrap() as u32;
        let xml = param::placeholder_paramdef_xml(&format!("SIZE_{size}"), size);
        assert_eq!(unix_lines(&xml), case["Text"]);
        let def = ParamDef::from_xml(xml.as_bytes(), true).unwrap();
        assert_eq!(Layout::of(&def, LATEST).unwrap().row_size, size);
    }
}

// ---- Damaged files ----

#[test]
fn damaged_files_fail_without_panicking() {
    let def = sample_def("sample.xml", true);
    let read_param = |data: &[u8]| {
        if let Ok(mut param) = Param::from_bytes(data) {
            if param.apply_paramdef(def.clone(), LATEST).is_ok() {
                describe_param(&param);
                let _ = param.to_bytes();
            }
        }
        if let Ok(mut param) = CellParam::from_bytes(data) {
            if param.apply_paramdef(&def, LATEST).is_ok() {
                let _ = param.to_bytes();
            }
        }
    };
    let read_def = |data: &[u8]| {
        if let Ok(def) = ParamDef::from_bytes(data) {
            let _ = (def.to_bytes(), def.to_xml(3, true), Layout::of(&def, LATEST), def.row_size());
            let _ = sb_params::cell_param::CellRow::new(0, None, &Arc::new(def));
        }
    };
    let damage = |data: &[u8], step: usize, read: &dyn Fn(&[u8])| {
        for length in (0..data.len()).step_by(step) {
            read(&data[..length]);
        }
        let mut data = data.to_vec();
        for i in (0..data.len()).step_by(step) {
            let old = data[i];
            for value in [0x80, 0xFF, old ^ 1] {
                data[i] = value;
                read(&data);
            }
            data[i] = old;
        }
    };

    let formats = json_fixture("formats.json");
    for case in formats.as_array().unwrap().iter().skip(1).step_by(9) {
        damage(&hex(&case["Data"]), 3, &read_param);
    }
    for case in json_fixture("legacy_names.json").as_array().unwrap().iter().step_by(4) {
        damage(&hex(&case["Data"]), 3, &read_param);
    }
    for version in FORMAT_VERSIONS {
        damage(&fixture(&format!("paramdefs/{version}_le.paramdef")), 7, &read_def);
    }
    let xml = fixture("sample.xml");
    for length in 0..xml.len() {
        let _ = ParamDef::from_xml(&xml[..length], true);
    }

    // The larger files, in about 60 places each
    for entry in std::fs::read_dir(fixture_path("params")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            continue;
        }
        let json: Json = serde_json::from_slice(&std::fs::read(path.with_extension("json")).unwrap()).unwrap();
        let xml = asset(json["Def"].as_str().unwrap());
        let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
        let data = std::fs::read(&path).unwrap();
        damage(&data, data.len() / 60 + 1, &|data| {
            if let Ok(mut param) = Param::from_bytes(data) {
                if param.apply_paramdef(def.clone(), LATEST).is_ok() {
                    describe_param(&param);
                    let _ = param.to_bytes();
                }
            }
        });
    }
}

/// The generator's random numbers.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % limit as u64) as usize
    }
}

/// The same damage as in the generator.
fn damage(data: &[u8], count: usize) -> Vec<Vec<u8>> {
    let mut random = Lcg(1);
    let change = |_| {
        let mut damaged = data.to_vec();
        match random.next(8) {
            0 => damaged.truncate(random.next(data.len())),
            1 => damaged.push(random.next(3) as u8),
            _ => {
                let i = if random.next(3) != 0 { random.next(data.len().min(0xA0)) } else { random.next(data.len()) };
                damaged[i] = match random.next(3) {
                    0 => random.next(256) as u8,
                    1 => damaged[i] ^ 1 << random.next(8),
                    _ => damaged[i].wrapping_add(1),
                };
            }
        }
        damaged
    };
    (0..count).map(change).collect()
}

fn damage_text(text: &str, count: usize) -> Vec<String> {
    let characters: Vec<char> = " \t<>/\"'=&;[]()0123456789.,-+!?axAX_#%\u{A0}é名".chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut random = Lcg(2);
    let change = |_| {
        let mut damaged = text.clone();
        let i = random.next(text.len());
        let c = characters[random.next(characters.len())];
        match random.next(3) {
            0 => drop(damaged.remove(i)),
            1 => damaged.insert(i, c),
            _ => damaged[i] = c,
        }
        damaged.into_iter().collect()
    };
    (0..count).map(change).collect()
}

/// The first 24 bits of the hash of what was read, or "error.".
fn short_hash(text: Option<String>) -> String {
    text.map_or("error.".into(), |text| hash(Some(text))[..6].into())
}

/// SoulsFormats drops the upper half of 64-bit offsets, so it reads something where Rust says the file is too short.
fn is_far(error: &sb_io::Error) -> bool {
    matches!(error, sb_io::Error::OutOfBounds { offset, .. } if i32::try_from(*offset).is_err())
}

/// The hash of the text, or None if C# can't be compared with.
fn compared(result: sb_io::Result<String>) -> Option<String> {
    match result {
        Err(error) if is_far(&error) => None,
        result => Some(short_hash(result.ok())),
    }
}

/// The text of what was read first, and more if the paramdef fits too.
fn with_paramdef(text: String, applied: sb_io::Result<String>) -> sb_io::Result<String> {
    match applied {
        Err(error) if is_far(&error) => Err(error),
        applied => Ok(text + &applied.unwrap_or_default()),
    }
}

fn damaged_param(data: &[u8], def: &Arc<ParamDef>) -> sb_io::Result<String> {
    let mut param = Param::from_bytes(data)?;
    let text = describe_param(&param);
    let applied = param.apply_paramdef(def.clone(), LATEST).and_then(|()| param.to_bytes());
    with_paramdef(text, applied.map(|written| describe_param(&param) + &hash(Some(written))))
}

fn damaged_cells(data: &[u8], def: &Arc<ParamDef>) -> sb_io::Result<String> {
    let mut param = CellParam::from_bytes(data)?;
    let text = format!("{}\t{}\n", param.param_type.as_deref().unwrap_or("null"), param.detected_size());
    let mut apply = || {
        let fits = if param.apply_paramdef_carefully(def, LATEST)? { "True" } else { "False" };
        param.apply_paramdef(def, LATEST)?;
        let written = param.to_bytes()?;
        Ok(format!("{fits}{}{}", describe_cells(&param), hash(Some(written))))
    };
    let applied = apply();
    with_paramdef(text, applied)
}

fn damaged_def(data: &[u8]) -> sb_io::Result<String> {
    let def = ParamDef::from_bytes(data)?;
    Ok(describe_def(&def) + &hash(def.to_bytes().ok()) + &hash(write_xml(&def, 3, true)))
}

fn damaged_xml(xml: &str) -> sb_io::Result<String> {
    ParamDef::from_xml(xml.as_bytes(), true).map(|def| describe_def(&def))
}

#[test]
fn damaged_files_are_read_as_in_csharp() {
    let param_def = sample_def("sample.xml", true);
    let cell_def = sample_def("sample.xml", false);
    let fixture = text_fixture("damaged.txt");
    let mut lines = fixture.lines();
    let mut wrong = Vec::new();
    while let Some((kind, data)) = lines.next().and_then(|line| line.split_once(' ')) {
        let data = hex(&data.into());
        let expected: Vec<&str> = lines.next().unwrap().split(' ').collect();
        let mut compare = |i: usize, expected: &str, actual: Option<String>, damaged: &str| {
            if actual.is_some_and(|actual| actual != expected) {
                wrong.push(format!("{kind} {i}: {expected} in C#\n{damaged}"));
            }
        };
        if kind == "tdf" {
            let text = std::str::from_utf8(&data).unwrap();
            for (i, damaged) in damage_text(text, expected.len()).iter().enumerate() {
                let tdf = ParamTdf::from_text(damaged).map(|tdf| describe_tdf(&tdf) + &unix_lines(&tdf.to_text()));
                compare(i, expected[i], compared(tdf), damaged);
            }
            continue;
        }
        if kind == "xml" {
            let text = std::str::from_utf8(&data).unwrap();
            for (i, damaged) in damage_text(text, expected.len()).iter().enumerate() {
                compare(i, expected[i], compared(damaged_xml(damaged)), damaged);
            }
            continue;
        }
        for (i, damaged) in damage(&data, expected.len()).iter().enumerate() {
            let text = format!("{damaged:02X?}");
            if kind == "paramdef" {
                compare(i, expected[i], compared(damaged_def(damaged)), &text);
                continue;
            }
            let (param, cells) = expected[i].split_at(6);
            // Rows that aren't evenly spaced differ on purpose, but must not panic
            let actual = compared(damaged_param(damaged, &param_def)).filter(|_| param != "uneven");
            compare(i, param, actual, &text);
            compare(i, cells, compared(damaged_cells(damaged, &cell_def)), &text);
        }
    }
    check(wrong);
}

// ---- Behaviour without a C# counterpart ----

#[test]
fn files_at_the_limits_are_read_as_in_csharp() {
    let mut wrong = Vec::new();
    for case in json_fixture("edges.json").as_array().unwrap() {
        let data = hex(&case["Data"]);
        let xml = case["Def"].as_str().unwrap().as_bytes();
        let def = |version_aware: bool| Arc::new(ParamDef::from_xml(xml, version_aware).unwrap());
        let param = compared(damaged_param(&data, &def(true))).unwrap();
        let cells = compared(damaged_cells(&data, &def(false))).unwrap();
        if param != case["Param"] || cells != case["Cells"] {
            wrong.push(format!("{}: {param}{cells}, {}{} in C#", case["Name"], case["Param"], case["Cells"]));
        }
    }
    check(wrong);
}

#[test]
fn rows_are_managed_as_in_andre() {
    let def = sample_def("sample.xml", true);
    for (steps, big_endian) in json_fixture("operations.json").as_array().unwrap().iter().zip([false, true]) {
        let mut param = Param::from_paramdef(def.clone(), big_endian, LATEST).unwrap();
        for step in steps.as_array().unwrap() {
            let step = step.as_str().unwrap();
            let parts: Vec<&str> = step.splitn(8, '\t').collect();
            let number = |i: usize| parts[i].parse::<usize>().unwrap();
            let id: i32 = parts[2].parse().unwrap();
            match parts[3] {
                "insert" => {
                    let name = Some(parts[6].to_string()).filter(|name| name != "null");
                    let row = DetachedRow { data: hex(&parts[7].into()), ..param.new_row(id, name) };
                    param.insert_row(number(4), row).unwrap();
                }
                "copy" => param.add_row(DetachedRow { id, ..param.copy_row(number(4)).unwrap() }).unwrap(),
                "remove" => drop(param.remove_row_at(number(4)).unwrap()),
                "order" => {
                    let order: Vec<usize> = parts[4].split(',').map(|i| i.parse().unwrap()).collect();
                    param.set_row_order(&order).unwrap();
                }
                "set" => {
                    let column = param.columns()[number(5)];
                    let value = column.parse_value(parts[6]).unwrap();
                    param.set_value(number(4), &column, &value).unwrap();
                }
                _ => param.clear_rows().unwrap(),
            }
            assert_eq!(hash(param.to_bytes().ok()), parts[0], "{step}");
            assert_eq!(param.index_of_id(id).map_or(-1, |i| i as i32).to_string(), parts[1], "{step}");
            assert_eq!(param.contains_row(id), parts[1] != "-1", "{step}");
        }
    }
}

/// C# copies the data by position, which gives rows each other's data once the order isn't that of the file.
#[test]
fn rows_keep_their_data_when_they_are_expanded() {
    let def = sample_def("sample.xml", true);
    let mut param = Param::from_paramdef(def, false, LATEST).unwrap();
    let size = param.row_size().unwrap();
    for i in 0..5 {
        param.add_row(DetachedRow { data: vec![i as u8 + 1; size as usize], ..param.new_row(i, None) }).unwrap();
    }
    param.remove_row_at(1).unwrap();
    param.set_row_order(&[3, 0, 2]).unwrap();
    assert!(!param.expand_row_size(size + 1, size + 4).unwrap());
    assert!(param.expand_row_size(size, size + 4).unwrap());
    for (i, id) in [4, 0, 3].into_iter().enumerate() {
        assert_eq!(param.rows()[i].id, id);
        let mut expected = vec![id as u8 + 1; size as usize];
        expected.extend([0; 4]);
        assert_eq!(param.row_data(i).unwrap(), expected);
    }
}

/// Reading XML is recursive, so without a limit a file could end the program by running out of stack.
#[test]
fn deeply_nested_xml_is_refused() {
    let nested = |depth: usize| "<a>".repeat(depth) + &"</a>".repeat(depth);
    let document = |start: &str, name: &str| {
        format!(
            "{start}<PARAMDEF><ParamType>{name}</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian>\
            <Unicode>True</Unicode><FormatVersion>203</FormatVersion></PARAMDEF>"
        )
    };
    let read = |text: String| ParamDef::from_xml(text.as_bytes(), false);
    assert!(read(document("", &nested(90))).is_ok());
    assert!(read(document("", &nested(200_000))).is_err());
    assert!(read(document("", &("<a>".repeat(200_000)))).is_err());
    assert!(read(document("", &"<a b='/>'>".repeat(200_000))).is_err());
    // Tags in comments and CDATA don't count, and neither do any number of tags next to each other
    assert!(read(document("", &format!("<!--{0}--><![CDATA[{0}]]><?p {0}?>", "<a>".repeat(500)))).is_ok());
    assert!(read(document("", &"<a/><a b='>' /><a></a>".repeat(500))).is_ok());
    // An entity must not hide them
    let entity = |value: &str| format!("<!DOCTYPE PARAMDEF [<!ENTITY e \"{value}\">]>");
    assert!(read(document(&entity(&nested(200_000)), "&e;")).is_err());
    for value in ["<!--", "<![CDATA[", "<?", "<a '", "<a b='"] {
        assert!(read(document(&entity(value), &nested(200_000))).is_err());
    }
    assert!(read(document(&entity(""), &"<a b='/>'>".repeat(200_000))).is_err());
    assert!(read(document(&entity("<a/>"), &"&e;<a/>".repeat(200))).is_ok());
}

#[test]
fn too_large_layouts_are_refused() {
    let def = |field: &str| {
        let xml = String::from_utf8(fixture("signed.xml")).unwrap().replace("u8 k", field);
        Arc::new(ParamDef::from_xml(xml.as_bytes(), true).unwrap())
    };
    assert!(Layout::of(&def("dummy8 k[2147483000]"), LATEST).is_ok());
    assert!(Layout::of(&def("dummy8 k[2147483647]"), LATEST).is_err());
    assert!(Layout::of(&def("fixstrW k[2147483647]"), LATEST).is_err());
}

#[test]
fn values_are_stored_in_both_byte_orders() {
    let def = sample_def("sample.xml", true);
    let mut files = 0;
    for case in json_fixture("formats.json").as_array().unwrap() {
        let data = hex(&case["Data"]);
        let mut param = Param::from_bytes(&data).unwrap();
        if param.apply_paramdef(def.clone(), LATEST).is_err() {
            continue;
        }
        // Every bit of the sample belongs to a field, so setting them all makes the same row, whatever was there before
        let mut copy = Param::new_like(&param);
        for (i, row) in param.rows().iter().enumerate() {
            let mut flipped = param.copy_row(i).unwrap();
            assert_eq!(flipped.id, row.id);
            for column in param.columns() {
                let value = param.value(i, column).unwrap();
                // A Shift JIS character that was cut in half can't be written again
                if !value.to_string().ends_with('・') {
                    let start = column.byte_offset() as usize;
                    let size = param_util::value_size(column.display_type()) * column.array_length();
                    flipped.data[start..start + size as usize].iter_mut().for_each(|b| *b = !*b);
                }
            }
            copy.add_row(flipped).unwrap();
            for column in param.columns().iter().rev() {
                let value = param.value(i, column).unwrap();
                if !value.to_string().ends_with('・') {
                    copy.set_value(i, column, &value).unwrap();
                }
            }
        }
        assert_eq!(copy.to_bytes().unwrap(), param.to_bytes().unwrap());
        files += 1;
    }
    assert_eq!(files, 96);
}

#[test]
fn params_without_a_type_are_written() {
    let def = sample_def("sample.xml", true);
    for case in json_fixture("untyped.json").as_array().unwrap() {
        let format_2d = FormatFlags1(case["Format2D"].as_u64().unwrap() as u8);
        let mut param = Param::from_paramdef(def.clone(), false, LATEST).unwrap();
        param.format_2d = format_2d;
        param.param_type = None;
        param.add_row(param.new_row(1, Some("a".into()))).unwrap();
        assert_eq!(param.to_bytes().unwrap(), hex(&case["Data"]));

        let mut cells = CellParam::new();
        cells.format_2d = format_2d;
        cells.rows.push(sb_params::cell_param::CellRow::new(1, Some("a".into()), &def).unwrap());
        cells.apply_paramdef(&def, LATEST).unwrap();
        assert_eq!(cells.to_bytes().unwrap(), hex(&case["Cells"]));
    }
}

/// Two rows whose offsets are the same data in the file.
#[test]
fn rows_that_share_data_are_edited_separately() {
    let def = sample_def("sample.xml", true);
    let mut param = Param::from_paramdef(def.clone(), false, LATEST).unwrap();
    param.format_2d = FormatFlags1::LONG_DATA_OFFSET;
    param.format_2e = FormatFlags2::UNICODE_ROW_NAMES;
    for id in 0..3 {
        param.add_row(param.new_row(id, None)).unwrap();
    }
    let mut data = param.to_bytes().unwrap();
    let headers = 0x40;
    let second: [u8; 8] = data[headers + 0x18 + 8..][..8].try_into().unwrap();
    data[headers + 0x30 + 8..][..8].copy_from_slice(&second);

    let mut param = Param::from_bytes(&data).unwrap();
    param.apply_paramdef(def, LATEST).unwrap();
    let column = *param.column("intSigned").unwrap();
    param.set_value(1, &column, &Value::I32(5)).unwrap();
    assert_eq!(param.value(1, &column).unwrap(), Value::I32(5));
    assert_eq!(param.value(2, &column).unwrap(), Value::I32(0));
}

#[test]
fn misuse_is_refused() {
    let def = sample_def("sample.xml", true);
    let mut param = Param::new();
    assert!(param.add_row(param.new_row(0, None)).is_err(), "no paramdef");
    param.apply_paramdef(def.clone(), LATEST).unwrap();
    assert!(param.apply_paramdef(def.clone(), LATEST).is_err(), "applied twice");
    param.param_type = Some("SAMPLE_PARAM_ST".into());
    param.add_row(param.new_row(0, None)).unwrap();

    assert!(param.insert_row(2, param.new_row(0, None)).is_err());
    assert!(param.remove_row_at(1).is_err());
    assert!(param.set_row_order(&[0, 0]).is_err());
    assert!(param.set_row_order(&[1]).is_err());
    assert_eq!(param.rows().len(), 1, "a refused order changes nothing");
    let column = *param.column("byteUnsigned").unwrap();
    assert!(param.set_value(0, &column, &Value::I32(1)).is_err(), "wrong type");
    let pad = *param.column("pad").unwrap();
    assert!(param.set_value(0, &pad, &Value::Bytes(vec![1; 6])).is_err(), "would overwrite the next field");
    param.set_value(0, &pad, &Value::Bytes(vec![1; 2])).unwrap();
    assert_eq!(param.value(0, &pad).unwrap().to_string(), "[1|1|0|0|0]");

    let mut other = Param::new_like(&param);
    other.add_row(param.copy_row(0).unwrap()).unwrap();
    assert!(param.rows_equal(0, &other, 0).unwrap());
    other.row_mut(0).unwrap().id = 1;
    assert!(!param.rows_equal(0, &other, 0).unwrap());

    param.big_endian = true;
    assert!(param.to_bytes().is_err(), "the data is little-endian");

    let row = param.new_row(0, None);
    for _ in param.rows().len()..=usize::from(u16::MAX) {
        param.add_row(row.clone()).unwrap();
    }
    param.big_endian = false;
    assert!(param.to_bytes().is_err(), "too many rows");
    param.remove_row_at(0).unwrap();
    assert!(param.to_bytes().is_ok());
}
