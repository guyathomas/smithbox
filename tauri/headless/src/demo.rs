//! One small command of each kind, to test the way from a component to Rust and back (`ui/e2e/arch-scaffold.spec.ts`).
//! It also shows how a module looks.

use sb_contract::event::{Cause, DocChanged};
use sb_contract::*;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

const HISTORY: HistoryId = HistoryId { editor: "test", view: 0 };

pub fn register(r: &mut Registry) {
    r.app_query("test/opened", |app, (): ()| Ok(app.parts.get::<Opened>().map_or(0, |opened| opened.0)));
    r.app_edit("test/count-opened", count_opened);
    r.app_task("test/open", open);
    r.query("test/number", number);
    r.edit("test/set-number", set_number);
    r.task("test/add-slowly", add_slowly);
    r.query("test/bytes", |_, count: u16| Ok(Bytes((0..count).map(|n| n as u8).collect())));
}

/// How many projects were opened.
#[derive(Default)]
struct Opened(u32);
impl Part for Opened {}

/// The only document of a demo project.
struct Number {
    doc: DocId,
    value: i32,
    version: u32,
}
impl Part for Number {}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NumberInfo {
    text: String,
    version: u32,
    docs: Vec<DocId>,
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetNumber {
    text: String,
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddSlowly {
    amount: i32,
    steps: u16,
}

fn count_opened(app: &mut App, (): ()) -> Result<u32> {
    let opened = app.parts.get_or_default::<Opened>();
    opened.0 += 1;
    Ok(opened.0)
}

fn open(cx: TaskContext, value: i32) -> Result<ProjectId> {
    cx.host().add_project(|project| {
        project.parts.insert(Number { doc: DocId(project.new_id()), value, version: project.version() });
        Ok(())
    })
}

fn number(project: &Project, (): ()) -> Result<NumberInfo> {
    let number = project.parts.get::<Number>()?;
    Ok(NumberInfo { text: number.value.to_string(), version: number.version, docs: vec![number.doc] })
}

fn set_number(project: &mut Project, args: SetNumber) -> Result<()> {
    let value = args.text.parse().map_err(|_| AppError::invalid(format!("\"{}\" is not a number", args.text)))?;
    change(project, value)
}

fn change(project: &mut Project, value: i32) -> Result<()> {
    let version = project.next_version();
    let number = project.parts.get_mut::<Number>()?;
    (number.value, number.version) = (value, version);
    let docs = vec![number.doc];
    let cause = Cause::Edit { history: HISTORY };
    project.emit(Event::DocChanged(DocChanged { project: project.id, cause, version, docs, ids: ChangedIds::All }));
    Ok(())
}

fn add_slowly(cx: TaskContext, args: AddSlowly) -> Result<i32> {
    cx.title("Adding slowly");
    let value = cx.read(|project| Ok(project.parts.get::<Number>()?.value))?;
    for step in 0..args.steps {
        cx.progress(step.into(), args.steps.into())?;
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let sum = value.saturating_add(args.amount);
    cx.edit(|project| change(project, sum))?;
    Ok(sum)
}
