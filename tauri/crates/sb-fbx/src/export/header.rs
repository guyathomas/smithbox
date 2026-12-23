//! The parts of an exported file around its objects.

use super::{property, stop_of, Builder, FbxExportSettings, FbxTimestamp};
use crate::interchange::InterchangeClip;
use crate::node::{FbxNode, FbxProperty, FbxValue};

const VERSION: i32 = 7400;

/// The pair of id and time that Blender writes, which the FBX SDK accepts as valid.
const FILE_ID: [u8; 16] =
    [0x28, 0xB3, 0x2A, 0xEB, 0xB6, 0x24, 0xCC, 0xC2, 0xBF, 0xC8, 0xB0, 0x2A, 0xA9, 0x2B, 0xFC, 0xF1];
const CREATION_TIME: &str = "1970-01-01 10:00:00:000";

/// All top-level nodes of the file.
pub(super) fn add_sections(
    builder: Builder,
    clips: &[InterchangeClip],
    takes: &[String],
    document_id: i64,
    settings: &FbxExportSettings,
) -> Vec<FbxNode> {
    let comments: Vec<&str> = clips.iter().map(|clip| &*clip.comment).filter(|comment| !comment.is_empty()).collect();
    let stops: Vec<i64> = clips.iter().map(stop_of).collect();
    let last_stop = stops.iter().copied().max().unwrap_or(0);
    let first_name = takes.first().map_or("", |name| name);
    let creator = &*settings.creator;
    vec![
        header(&comments.join(" | "), creator, settings.created),
        FbxNode::new("FileId").with(FbxValue::Raw(FILE_ID.to_vec())),
        FbxNode::new("CreationTime").with(CREATION_TIME),
        FbxNode::new("Creator").with(creator),
        global_settings(clips.first().map_or(30.0, |clip| clip.frame_rate), last_stop),
        documents(document_id, first_name),
        FbxNode::new("References"),
        definitions(&builder),
        builder.objects,
        builder.connections,
        take_list(takes, &stops),
    ]
}

fn header(comment: &str, creator: &str, created: FbxTimestamp) -> FbxNode {
    let mut header = FbxNode::new("FBXHeaderExtension");
    header.add_value("FBXHeaderVersion", 1003);
    header.add_value("FBXVersion", VERSION);
    header.add_value("EncryptionType", 0);
    let stamp = header.add(FbxNode::new("CreationTimeStamp"));
    for (name, value) in [
        ("Version", 1000),
        ("Year", created.year),
        ("Month", created.month),
        ("Day", created.day),
        ("Hour", created.hour),
        ("Minute", created.minute),
        ("Second", created.second),
        ("Millisecond", created.millisecond),
    ] {
        stamp.add_value(name, value);
    }
    header.add_value("Creator", creator);

    let scene_info = FbxNode::new("SceneInfo").with(FbxProperty::object_name("GlobalInfo", "SceneInfo"));
    let info = header.add(scene_info.with("UserData"));
    info.add_value("Type", "UserData");
    info.add_value("Version", 100);
    let meta = info.add(FbxNode::new("MetaData"));
    meta.add_value("Version", 100);
    for name in ["Title", "Subject", "Author", "Keywords", "Revision"] {
        meta.add_value(name, "");
    }
    meta.add_value("Comment", comment);
    info.add(FbxNode::new("Properties70")).children = vec![
        property("Original|ApplicationName", "KString", "", "").with(creator),
        property("LastSaved|ApplicationName", "KString", "", "").with(creator),
    ];
    header
}

fn global_settings(frame_rate: f64, stop: i64) -> FbxNode {
    let mut settings = FbxNode::new("GlobalSettings");
    settings.add_value("Version", 1000);
    let integer = |name, value: i32| property(name, "int", "Integer", "").with(value);
    let number = |name, value: f64| property(name, "double", "Number", "").with(value);
    let choice = |name, value: i32| property(name, "enum", "", "").with(value);
    let time = |name, value: i64| property(name, "KTime", "Time", "").with(value);
    settings.add(FbxNode::new("Properties70")).children = vec![
        // Y up, Z front, X across, as Maya writes it
        integer("UpAxis", 1),
        integer("UpAxisSign", 1),
        integer("FrontAxis", 2),
        integer("FrontAxisSign", 1),
        integer("CoordAxis", 0),
        integer("CoordAxisSign", 1),
        integer("OriginalUpAxis", 1),
        integer("OriginalUpAxisSign", 1),
        // Metres: 100 cm
        number("UnitScaleFactor", 100.0),
        number("OriginalUnitScaleFactor", 100.0),
        property("AmbientColor", "ColorRGB", "Color", "").with(0.0).with(0.0).with(0.0),
        property("DefaultCamera", "KString", "", "").with("Producer Perspective"),
        choice("TimeMode", time_mode(frame_rate)),
        choice("TimeProtocol", 2),
        choice("SnapOnFrameMode", 0),
        time("TimeSpanStart", 0),
        time("TimeSpanStop", stop),
        number("CustomFrameRate", frame_rate),
    ];
    settings
}

/// FBX's number for a frame rate. 14 is for all that have none.
fn time_mode(frame_rate: f64) -> i32 {
    match (frame_rate * 1000.0).round_ties_even() as i64 {
        120_000 => 1,
        100_000 => 2,
        60_000 => 3,
        50_000 => 4,
        48_000 => 5,
        30_000 => 6,
        24_000 => 11,
        _ => 14,
    }
}

fn documents(id: i64, take: &str) -> FbxNode {
    let mut documents = FbxNode::new("Documents");
    documents.add_value("Count", 1);
    let document = documents.add(FbxNode::new("Document").with(id).with("Scene").with("Scene"));
    document.add(FbxNode::new("Properties70")).children =
        vec![property("SourceObject", "object", "", ""), property("ActiveAnimStackName", "KString", "", "").with(take)];
    document.add_value("RootNode", 0i64);
    documents
}

fn definitions(builder: &Builder) -> FbxNode {
    let mut definitions = FbxNode::new("Definitions");
    definitions.add_value("Version", 100);
    definitions.add_value("Count", 1 + builder.counts.values().sum::<i32>());
    let settings = [(&"GlobalSettings", &1)];
    for (&kind, &count) in settings.into_iter().chain(&builder.counts) {
        definitions.add(FbxNode::new("ObjectType").with(kind)).add_value("Count", count);
    }
    definitions
}

fn take_list(names: &[String], stops: &[i64]) -> FbxNode {
    let mut takes = FbxNode::new("Takes");
    takes.add_value("Current", names.first().map_or("", |name| name));
    for (name, &stop) in names.iter().zip(stops) {
        let take = takes.add(FbxNode::new("Take").with(&**name));
        take.add_value("FileName", format!("{name}.tak"));
        for span in ["LocalTime", "ReferenceTime"] {
            take.add(FbxNode::new(span).with(0i64).with(stop));
        }
    }
    takes
}
