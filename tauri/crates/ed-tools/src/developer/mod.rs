//! Development exports and byte-perfect checks. The Developer Kit can
//! inspect multiple unmodified games independently of the open project.
mod dictionary;
mod kit;
mod layout;
mod materials;
mod output;
mod params;
mod report;
mod resources;
mod validate;
mod wiki;
mod xml;

use ed_param::{bank::ParamBanks, edit_core::ParamViews};
use output::{Destination, Output};
use report::Report;
use sb_contract::{AppError, InFile, Project, Registry, Result, Shared, TaskContext};
use sb_settings::{settings::json, Settings};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.app_task("developer/generate", generate);
    r.query("developer/params", params);
    r.query("developer/wiki", wiki::export);
    r.task("developer/validate", validate::run);
    r.task("developer/materials", materials);
    r.query("developer/resources", resources::page);
    r.edit("developer/resources/clear", resources::clear);
    kit::register(r);
}

fn enabled(shared: &Shared) -> Result<()> {
    if shared.get::<Settings>().developer.Developer_Enable_Tools {
        Ok(())
    } else {
        Err(AppError::refused("Enable Developer Tools in Settings."))
    }
}

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperGeneration")]
struct Generate {
    kind: Generator,
    source: String,
    destination: Destination,
}

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperGenerator")]
enum Generator {
    FileDictionary,
    Uxm,
    ParamdefXml,
    Layout,
    DlcLayout,
}

fn generate(cx: TaskContext, args: Generate) -> Result<Report> {
    enabled(cx.shared())?;
    let to = Output::new(&cx, &args.destination)?;
    let mut report = Report::default();
    match args.kind {
        Generator::FileDictionary => {
            let root = output::existing(&args.source)?;
            let dictionary = dictionary::unpacked(&root, &|| cx.check())?;
            report.checked = dictionary.entries.len();
            to.json(&cx, &mut report, "new_dict.json", &dictionary)?;
        }
        Generator::Uxm => {
            let source = Path::new(&args.source);
            if !source.is_absolute() || !source.is_file() {
                return Err(AppError::invalid("Select a UXM file list."));
            }
            let filename =
                source.file_name().and_then(|s| s.to_str()).ok_or_else(|| AppError::invalid("Invalid file name."))?;
            let bytes = fs::read(source).in_file(source)?;
            let dictionary = dictionary::uxm(&json::decode(&bytes), &|| cx.check())?;
            report.checked = dictionary.entries.len();
            to.json(&cx, &mut report, &format!("{filename}.json"), &dictionary)?;
        }
        Generator::ParamdefXml => return xml::convert(&cx, &args.source, &to),
        Generator::Layout | Generator::DlcLayout => {
            let data = layout::layout(matches!(args.kind, Generator::DlcLayout));
            report.checked = data.lines().count();
            to.bytes(&cx, &mut report, "layout_export.txt", data.as_bytes())?;
        }
    }
    Ok(report)
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperParams")]
struct Params {
    names: Vec<String>,
    selected: Option<String>,
}

fn params(p: &Project, (): ()) -> Result<Params> {
    enabled(&p.shared)?;
    let banks = p.parts.get::<ParamBanks>()?;
    let selected = p.parts.get::<ParamViews>().ok().and_then(|v| params::selected(banks, v));
    Ok(Params { names: banks.primary.docs().map(|d| d.name.clone()).collect(), selected })
}

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperMaterials")]
struct Materials {
    groups: bool,
    filter: String,
    destination: Destination,
}

fn materials(cx: TaskContext, args: Materials) -> Result<Report> {
    enabled(cx.shared())?;
    let to = Output::new(&cx, &args.destination)?;
    if args.groups {
        materials::groups(&cx, &to)
    } else {
        materials::dump(&cx, &to, &args.filter)
    }
}
