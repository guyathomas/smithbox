//! Copies one map piece into another map, for the Model Browser (`MapPiecePortTool.cs`).

use std::collections::HashSet;

use sb_contract::{AppError, ErrorCode, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::parts::{copy_textures, PartTextures, TextureTexts, TexturesToCopy, TransferReport};
use super::port::{plan, with_number, write, Plan, Told};
use super::scan::{scan, Model, ScanInput};

pub(super) fn register(r: &mut Registry) {
    r.query("map/piece-port/plan", state);
    r.task("map/piece-port/scan", |cx, args: PiecePortArgs| {
        let input = cx.read(|project| scan_input(project, &args))?;
        scan(&cx, &input)
    });
    r.task("map/piece-port/run", |cx, args: RunPiecePort| run(&cx, args));
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapPiecePortArgs")]
pub struct PiecePortArgs {
    /// The map whose folder has the map piece.
    pub folder: String,
    /// The name of its file.
    pub piece: String,
    /// The map that gets it.
    pub map: String,
    /// Of the copy. Without one it is the first that is free.
    pub number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPiecePortPlan")]
pub struct PiecePortPlan {
    pub number: String,
    /// The name of the new file.
    pub file: String,
    /// What the map calls it.
    pub model_name: String,
    /// What is wrong with the number.
    pub problem: Option<String>,
    pub textures: PartTextures,
}

fn first_plan(project: &Project, args: &PiecePortArgs) -> Result<Plan> {
    let model = project.parts.get::<ProjectModel>()?;
    let words = project.shared.get::<Localization>();
    plan(model, &words, (&args.folder, &args.piece), &args.map, &mut HashSet::new()).map_err(AppError::refused)
}

fn chosen_plan(project: &Project, args: &PiecePortArgs) -> Result<Told<Plan>> {
    let plan = first_plan(project, args)?;
    let model = project.parts.get::<ProjectModel>()?;
    Ok(match &args.number {
        Some(number) => with_number(model, &project.shared.get::<Localization>(), plan, number),
        None => Ok(plan),
    })
}

fn state(project: &Project, args: PiecePortArgs) -> Result<PiecePortPlan> {
    let model = project.parts.get::<ProjectModel>()?;
    let textures = PartTextures::of(model.descriptor.project_type);
    Ok(match chosen_plan(project, &args)? {
        Ok(plan) => PiecePortPlan {
            file: plan.stem(model),
            model_name: plan.model_name(model),
            number: plan.number,
            problem: None,
            textures,
        },
        Err(problem) => PiecePortPlan {
            number: args.number.unwrap_or_default(),
            file: String::new(),
            model_name: String::new(),
            problem: Some(problem),
            textures,
        },
    })
}

/// The copy is the same model, so it uses the same textures.
fn scan_input(project: &Project, args: &PiecePortArgs) -> Result<ScanInput> {
    let plan = first_plan(project, args)?;
    let (name, inner) = (plan.source_stem.clone(), plan.source_stem);
    ScanInput::new(project, &args.map, vec![Model { name, container: Some(plan.source), inner, parts: 1 }])
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunMapPiecePort")]
pub struct RunPiecePort {
    #[serde(flatten)]
    #[ts(flatten)]
    pub port: PiecePortArgs,
    pub textures: TexturesToCopy,
}

/// What came of it. The caller gives the selected parts the new model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPiecePortReport")]
pub struct PiecePortReport {
    pub model_name: String,
    #[serde(flatten)]
    #[ts(flatten)]
    pub report: TransferReport,
}

fn run(cx: &TaskContext, args: RunPiecePort) -> Result<PiecePortReport> {
    let words = cx.shared().get::<Localization>();
    let (piece, input) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let plan = chosen_plan(project, &args.port)?.map_err(AppError::refused)?;
        let piece = plan.prepare(model, &words).map_err(AppError::refused)?;
        let input = matches!(args.textures, TexturesToCopy::Missing).then(|| scan_input(project, &args.port));
        Ok((piece, input.transpose()?))
    })?;
    if let Some(error) = write(&cx.part(0.0, 0.1), std::slice::from_ref(&piece))?.into_iter().flatten().next() {
        return Err(AppError::refused(error));
    }
    let done = [piece.plan.source_stem.as_str(), &piece.stem, piece.path.as_str()];
    let mut text = words.format("MAP_MapPiecePort_Done", &[&done[0], &done[1], &done[2]]);
    let mut problems = Vec::new();
    // The file is there: what goes wrong from here on is only told
    match copy_textures(&cx.part(0.1, 1.0), &words, TextureTexts::PIECE, &args.port.map, args.textures, input) {
        Ok(None) => {}
        Ok(Some((lines, errors))) => {
            text = format!("{text}\n{lines}");
            problems = errors;
        }
        Err(error) if error.code == ErrorCode::Cancelled => {}
        Err(error) => {
            text = format!("{text}\n{}", words.format("MAP_MapPiecePort_Failed", &[&error.message]));
            problems.push(error.message);
        }
    }
    problems.iter().for_each(|problem| tracing::error!("{problem}"));
    tracing::info!("{text}");
    Ok(PiecePortReport { model_name: piece.model_name, report: TransferReport { text, problems } })
}
