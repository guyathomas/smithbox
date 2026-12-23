use std::path::Path;

use sb_settings::Localization;
use serde::Deserialize;

use super::csv::{delimiter, push_field, push_name, read, Record};

/// What the C# reads from a text (`ParamIO.ParseCsv`).
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    text: String,
    separator: char,
    records: Vec<Expected>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Expected {
    line: usize,
    fields: Vec<String>,
    quoted: Vec<bool>,
}

fn plain(records: Vec<Record>) -> Vec<Expected> {
    let plain = |record: Record| Expected {
        line: record.line,
        quoted: record.fields.iter().map(|field| field.is_quoted).collect(),
        fields: record.fields.into_iter().map(|field| field.text.into_owned()).collect(),
    };
    records.into_iter().map(plain).collect()
}

#[test]
fn text_is_read_as_in_csharp() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data_transfer/parse.json");
    let cases: Vec<Case> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(cases.len() > 90);
    for case in cases {
        let records = read(&case.text, case.separator, &Localization::default());
        // Between spaces the quote behind the a opens another field, which C# reads to the end
        if case.text.contains("  a  ") && case.separator == ' ' {
            assert!(records.is_err());
            continue;
        }
        let records = records.unwrap();
        assert_eq!(plain(records), case.records, "{:?} by {:?}", case.text, case.separator);
    }
}

#[test]
fn what_is_written_is_read_again() {
    let texts = [
        "",
        " ",
        "a",
        "null",
        "a,b",
        "\"",
        "\"\"",
        "a\"b",
        "two\nlines",
        "\r",
        "a\r\nb",
        " lead",
        "trail\t",
        "-1.5E-05",
        "[1|2|3]",
        "名前",
        "\u{a0}x\u{3000}",
        "ID",
        ",,",
        "\"a\",\"b\"",
    ];
    for delimiter in [',', ';', '\t', ' ', '.', '-', '1', 'E', '|', 'n', '[', '名', '\u{a0}'] {
        let mut out = String::new();
        for (index, text) in texts.iter().chain(&texts).enumerate() {
            push_field(&mut out, &index.to_string(), delimiter);
            out.push(delimiter);
            push_field(&mut out, text, delimiter);
            out.push(delimiter);
            push_name(&mut out, text, delimiter);
            out.push('\n');
        }
        let words = Localization::default();
        let records = read(&out, delimiter, &words).unwrap();
        assert_eq!(records.len(), texts.len() * 2, "{delimiter:?}");
        for (index, (record, text)) in records.iter().zip(texts.iter().chain(&texts)).enumerate() {
            assert_eq!(record.text(0), index.to_string(), "{delimiter:?}");
            assert_eq!(record.text(1), *text, "{delimiter:?}");
            assert_eq!(record.fields[2].name(), *text, "{delimiter:?}");
            assert_eq!(record.fields.len(), 3);
        }
    }
}

#[test]
fn quotes_that_go_wrong() {
    let words = Localization::default();
    let texts =
        |text| plain(read(text, ',', &words).unwrap()).into_iter().map(|record| record.fields).collect::<Vec<_>>();
    // C# keeps the space
    assert_eq!(texts("1,\"a\" ,b"), [["1", "a", "b"]]);
    assert_eq!(texts("\u{feff}ID,\u{feff}x"), [["ID", "\u{feff}x"]]);
    // C# reads all that is left into this field
    let error = read("1,a\n2,\"b\n3,c\n4,d\n", ',', &words).unwrap_err();
    assert_eq!(error.message, "PARAM_DataTransfer_Open_Quote");
}

#[test]
fn delimiters() {
    let words = Localization::default();
    let read = |setting| delimiter(setting, &words).ok();
    assert_eq!([read(","), read(";;"), read("\\t"), read("\t"), read("")], [',', ';', '\t', '\t', ','].map(Some));
    assert_eq!([read("\\"), read("\""), read("\n"), read("\r\n")], [Some('\\'), None, None, None]);
}
