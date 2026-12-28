//! Commands, projects, events and tasks through the host, as the transports use it.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::{Navigate, ViewChange, ViewChanged};
use sb_contract::*;
use serde::Deserialize;
use serde_json::{json, Value};
use ts_rs::TS;

#[derive(Default)]
struct Doc {
    value: i32,
    unsaved: bool,
}
impl Part for Doc {}

#[derive(Clone, Default, PartialEq, Debug)]
struct Settings {
    limit: i32,
}

#[derive(Default)]
struct Count(i32);
impl Part for Count {}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct SetArgs {
    new_value: i32,
}

fn set(project: &mut Project, args: SetArgs) -> Result<i32> {
    if args.new_value > project.shared.get::<Settings>().limit {
        return Err(AppError::invalid("too much"));
    }
    project.emit(navigate(project.id, format!("test/{}", args.new_value)));
    Ok(std::mem::replace(&mut project.parts.get_mut::<Doc>()?.value, args.new_value))
}

fn navigate(project: ProjectId, command: String) -> Event {
    Event::Navigate(Navigate { project, command })
}

struct TestEditor;
impl Editor for TestEditor {
    fn id(&self) -> &'static str {
        "test"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn mark_unsaved(&self, project: &mut Project) {
        project.parts.get_mut::<Doc>().unwrap().unsaved = true;
    }
}

fn register(r: &mut Registry) {
    r.query("test/get", |project, (): ()| Ok(project.parts.get::<Doc>()?.value));
    r.query("test/bytes", |_, count: usize| Ok(Bytes(vec![7; count])));
    r.query("test/panic", |_, (): ()| -> Result<()> { panic!("query") });
    r.edit("test/set", set);
    r.edit("test/panic-edit", |project, (): ()| -> Result<()> {
        project.parts.get_mut::<Doc>()?.value = -1;
        panic!("edit {}", 1)
    });
    r.task("test/add", |cx, by: i32| {
        cx.title("Adding");
        let value = cx.read(|project| Ok(project.parts.get::<Doc>()?.value))?;
        cx.progress(1, 2)?;
        cx.edit(|project| {
            project.parts.get_mut::<Doc>()?.value = value + by;
            Ok(value + by)
        })
    });
    r.task("test/bytes-task", |_, (): ()| Ok(Bytes(vec![1, 2])));
    r.task("test/wait", |cx, (): ()| -> Result<()> {
        loop {
            cx.progress(0, 1)?;
            std::thread::yield_now();
        }
    });
    r.task("test/nested", |cx, (): ()| cx.read(|_| cx.edit(|_| Ok(()))));
    r.app_query("test/count", |app, (): ()| Ok(app.parts.get::<Count>().map_or(0, |count| count.0)));
    r.app_edit("test/count-up", |app, (): ()| {
        app.parts.get_or_default::<Count>().0 += 1;
        Ok(())
    });
    r.app_task("test/open", |cx, value: i32| {
        cx.host().add_project(|project| {
            project.parts.insert(Doc { value, unsaved: false });
            Ok(())
        })
    });
    r.editor(Arc::new(TestEditor));
}

struct Setup {
    host: Arc<Host>,
    project: ProjectId,
    events: Arc<Mutex<Vec<Event>>>,
}

fn setup() -> Setup {
    let shared = Shared::default();
    shared.update(|settings: &mut Settings| settings.limit = 100);
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    registry.module("sb-contract/test", register);
    let host = Host::new(shared, registry);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    host.subscribe(Arc::new(move |event: &Event| sink.lock().push(event.clone())));
    let project = host
        .add_project(|project| {
            project.parts.insert(Doc { value: 1, unsaved: false });
            Ok(())
        })
        .unwrap();
    Setup { host, project, events }
}

impl Setup {
    fn answer(&self, name: &str, project: Option<ProjectId>, args: Value) -> Result<Answer> {
        self.host.call(Call { name: name.to_owned(), project, args })
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        self.answer(name, Some(self.project), args).map(json_of)
    }

    fn code(&self, name: &str, args: Value) -> ErrorCode {
        self.call(name, args).unwrap_err().code
    }

    fn start(&self, name: &str, args: Value) -> TaskId {
        serde_json::from_value(self.call(name, args).unwrap()).unwrap()
    }

    fn task(&self, name: &str, args: Value) -> Result<Answer> {
        self.host.shared.tasks().wait(self.start(name, args))
    }

    fn commands(&self) -> Vec<String> {
        let events = self.events.lock();
        events.iter().filter_map(|e| if let Event::Navigate(n) = e { Some(n.command.clone()) } else { None }).collect()
    }
}

fn json_of(answer: Answer) -> Value {
    let Answer::Json(text) = answer else { panic!("bytes") };
    serde_json::from_str(&text).unwrap()
}

#[test]
fn queries_and_edits() {
    let t = setup();
    assert_eq!(t.call("test/get", Value::Null).unwrap(), 1);
    assert_eq!(t.call("test/set", json!({ "newValue": 5 })).unwrap(), 1);
    assert_eq!(t.call("test/get", Value::Null).unwrap(), 5);
    assert_eq!(t.answer("test/bytes", Some(t.project), json!(3)).unwrap(), Answer::Bytes(vec![7; 3]));
}

#[test]
fn app_commands_need_no_project() {
    let t = setup();
    t.answer("test/count-up", None, Value::Null).unwrap();
    assert_eq!(t.answer("test/count", None, Value::Null).unwrap(), Answer::Json("1".to_owned()));
    let task = json_of(t.answer("test/open", None, json!(8)).unwrap());
    let opened = json_of(t.host.shared.tasks().wait(serde_json::from_value(task).unwrap()).unwrap());
    let opened: ProjectId = serde_json::from_value(opened).unwrap();
    assert_ne!(opened, t.project);
    assert_eq!(t.answer("test/get", Some(opened), Value::Null).unwrap(), Answer::Json("8".to_owned()));
}

#[test]
fn wrong_calls() {
    let t = setup();
    assert_eq!(t.code("test/nothing", Value::Null), ErrorCode::NotFound);
    assert_eq!(t.code("test/set", json!({ "new_value": 5 })), ErrorCode::Invalid);
    assert_eq!(t.code("test/set", json!({ "newValue": 500 })), ErrorCode::Invalid);
    assert_eq!(t.code("test/add", json!("text")), ErrorCode::Invalid);
    for name in ["test/get", "test/set", "test/add"] {
        assert_eq!(t.answer(name, None, json!(1)).unwrap_err().code, ErrorCode::Invalid, "{name}");
        let args = if name == "test/set" { json!({ "newValue": 5 }) } else { json!(null) };
        let args = if name == "test/add" { json!(1) } else { args };
        assert_eq!(t.answer(name, Some(ProjectId(99)), args).unwrap_err().code, ErrorCode::NotFound, "{name}");
    }
    t.host.edit_project(t.project, |project| Ok(project.parts.remove::<Doc>().is_some())).unwrap();
    assert_eq!(t.code("test/get", Value::Null), ErrorCode::NotLoaded);
}

#[test]
fn a_panic_fails_only_its_command() {
    let t = setup();
    let error = t.call("test/panic-edit", Value::Null).unwrap_err();
    assert_eq!((error.code, error.details.as_deref()), (ErrorCode::Internal, Some("panic: edit 1")));
    let unsaved = t.host.read_project(t.project, |project| Ok(project.parts.get::<Doc>()?.unsaved));
    assert_eq!(unsaved, Ok(true));
    assert_eq!(t.code("test/panic", Value::Null), ErrorCode::Internal);
    assert_eq!(t.call("test/get", Value::Null).unwrap(), -1);
    assert!(!in_command());
}

#[test]
fn a_second_lock_is_an_error_and_not_a_deadlock() {
    let t = setup();
    assert_eq!(t.task("test/nested", Value::Null).unwrap_err().code, ErrorCode::Internal);
    // App, then project, is the allowed order
    assert_eq!(t.host.read_app(|_| t.host.read_project(t.project, |_| Ok(1))), Ok(1));
    assert!(t.host.read_project(t.project, |_| t.host.read_app(|_| Ok(1))).is_err());
}

#[test]
fn events_come_after_the_lock_and_in_order() {
    let t = setup();
    let host = Arc::downgrade(&t.host);
    let project = t.project;
    let free = Arc::new(AtomicBool::new(false));
    let seen = free.clone();
    t.host.subscribe(Arc::new(move |event: &Event| {
        if matches!(event, Event::Navigate(_)) {
            // From another thread, as this one would get an error instead of waiting
            let host = host.upgrade().unwrap();
            let read = std::thread::spawn(move || host.read_project(project, |_| Ok(()))).join().unwrap();
            seen.store(read.is_ok(), SeqCst);
        }
    }));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let host = t.host.clone();
            std::thread::spawn(move || {
                for _ in 0..50 {
                    let command = |project: &mut Project| {
                        let doc = project.parts.get_mut::<Doc>()?;
                        doc.value += 1;
                        project.emit(navigate(project.id, project.parts.get::<Doc>()?.value.to_string()));
                        Ok(())
                    };
                    host.edit_project(project, command).unwrap();
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|thread| thread.join().unwrap());
    assert_eq!(t.commands(), (2..=201).map(|n| n.to_string()).collect::<Vec<_>>());
    assert!(free.load(SeqCst));
}

#[test]
fn a_sink_may_emit() {
    let t = setup();
    let host = Arc::downgrade(&t.host);
    t.host.subscribe(Arc::new(move |event: &Event| {
        if let Event::LocaleChanged = event {
            host.upgrade().unwrap().emit(navigate(ProjectId(1), "after".to_owned()));
        }
    }));
    t.host.emit(Event::LocaleChanged);
    assert_eq!(t.commands(), ["after"]);
}

#[test]
fn a_failed_edit_still_sends_its_events() {
    let t = setup();
    let result: Result<()> = t.host.edit_project(t.project, |project| {
        project.emit(navigate(project.id, "half".to_owned()));
        Err(AppError::refused("no"))
    });
    assert!(result.is_err());
    assert_eq!(t.commands(), ["half"]);
}

#[test]
fn tasks_give_their_result_once() {
    let t = setup();
    assert_eq!(t.task("test/add", json!(4)).unwrap(), Answer::Json("5".to_owned()));
    assert_eq!(t.call("test/get", Value::Null).unwrap(), 5);
    let infos: Vec<_> = t
        .events
        .lock()
        .iter()
        .filter_map(|e| if let Event::Task(info) = e { Some(info.clone()) } else { None })
        .collect();
    assert_eq!(infos[0].state, TaskState::Running);
    assert!(infos.iter().any(|info| info.title == "Adding" && info.command == "test/add"));

    let task = t.start("test/add", json!(1));
    let result = loop {
        let result = t.call("task/result", json!({ "task": task })).unwrap();
        if result["kind"] != "Pending" {
            break result;
        }
    };
    assert_eq!(result, json!({ "kind": "Done", "result": 6 }));
    assert_eq!(t.code("task/result", json!({ "task": task })), ErrorCode::NotFound);
}

#[test]
fn a_task_can_answer_with_bytes() {
    let t = setup();
    // Often, because the task may finish at any point of a `task/result`
    for _ in 0..2000 {
        let task = json!({ "task": t.start("test/bytes-task", Value::Null) });
        while t.call("task/result", task.clone()).unwrap() == json!({ "kind": "Pending" }) {}
        assert_eq!(t.call("task/result", task.clone()).unwrap(), json!({ "kind": "Bytes" }));
        assert_eq!(t.answer("task/bytes", None, task).unwrap(), Answer::Bytes(vec![1, 2]));
    }
}

#[test]
fn tasks_are_cancelled_by_the_user_and_with_their_project() {
    let t = setup();
    let first = t.start("test/wait", Value::Null);
    t.call("task/cancel", json!({ "task": first })).unwrap();
    assert_eq!(t.host.shared.tasks().wait(first).unwrap_err().code, ErrorCode::Cancelled);

    let second = t.start("test/wait", Value::Null);
    t.host.close_project(t.project, |_| Ok(())).unwrap();
    assert_eq!(t.host.shared.tasks().wait(second).unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn more_tasks_than_cores_all_run() {
    let t = setup();
    let tasks: Vec<_> = (0..40).map(|_| t.start("test/add", json!(0))).collect();
    for task in tasks {
        assert_eq!(t.host.shared.tasks().wait(task).unwrap(), Answer::Json("1".to_owned()));
    }
    assert!(t.host.shared.tasks().list().is_empty());
}

#[test]
fn only_work_cancelled_in_the_queue_runs_its_cleanup() {
    let limit = std::thread::available_parallelism().unwrap().get().max(2);
    let gate = Arc::new(std::sync::Barrier::new(limit + 1));
    let entered = gate.clone();
    let (ready, running) = channel();
    let (release, released) = channel();
    let mut registry = Registry::default();
    registry.module("sb-contract/queue", move |r| {
        r.task_with_queued_cancel(
            "test/hold",
            move |cx, held: bool| {
                if held {
                    ready.send(()).unwrap();
                    entered.wait();
                }
                cx.check()
            },
            move |cx, held| {
                assert_eq!(cx.check().unwrap_err().code, ErrorCode::Cancelled);
                cx.uncancellable().edit(|_| {
                    release.send(held).unwrap();
                    Ok(())
                })
            },
        );
    });
    let host = Host::new(Shared::default(), registry);
    let project = host.add_project(|_| Ok(())).unwrap();
    let start = |project, held: bool| {
        let call = Call { name: "test/hold".into(), project: Some(project), args: json!(held) };
        serde_json::from_value::<TaskId>(json_of(host.call(call).unwrap())).unwrap()
    };
    let held = (0..limit).map(|_| start(project, true)).collect::<Vec<_>>();
    for _ in &held {
        running.recv().unwrap();
    }
    let pending = start(project, false);
    let closing = host.add_project(|_| Ok(())).unwrap();
    let gone = start(closing, false);
    host.close_project(closing, |_| Ok(())).unwrap();
    let tasks = host.shared.tasks();
    tasks.cancel(held[0]).unwrap();
    tasks.cancel(pending).unwrap();
    gate.wait();
    assert_eq!(tasks.wait(pending).unwrap_err().code, ErrorCode::Cancelled);
    // Cleanup cannot enter the closed project, even uncancellable. The
    // task still reports cancellation, as for a running task at close.
    assert_eq!(tasks.wait(gone).unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(released.try_recv(), Ok(false));
    assert_eq!(tasks.wait(held[0]).unwrap_err().code, ErrorCode::Cancelled);
    for &id in &held[1..] {
        tasks.wait(id).unwrap();
    }
    assert!(released.try_recv().is_err());
}

#[test]
fn an_uncancellable_part_goes_on() {
    let t = setup();
    let (sender, receiver) = channel();
    let mut registry = Registry::default();
    let sender = Mutex::new(sender);
    registry.module("sb-contract/save", move |r| {
        r.task("test/save", move |cx, (): ()| {
            cx.host().shared.tasks().cancel(cx.shared().tasks().list()[0].id)?;
            sender.lock().send((cx.check().is_err(), cx.uncancellable().edit(|_| Ok(())).is_ok())).unwrap();
            Ok(())
        });
    });
    let host = Host::new(Shared::default(), registry);
    let project = host.add_project(|_| Ok(())).unwrap();
    host.call(Call { name: "test/save".to_owned(), project: Some(project), args: Value::Null }).unwrap();
    assert_eq!(receiver.recv().unwrap(), (true, true));
    drop(t);
}

#[test]
fn closing_can_be_refused() {
    let t = setup();
    let refused = t.host.close_project(t.project, |_| Err(AppError::refused("unsaved")));
    assert_eq!(refused.unwrap_err().code, ErrorCode::Refused);
    assert_eq!(t.call("test/get", Value::Null).unwrap(), 1);
    t.host.close_project(t.project, |_| Ok(())).unwrap();
    assert_eq!(t.code("test/get", Value::Null), ErrorCode::NotFound);
    assert_eq!(t.host.projects(), []);
}

#[test]
fn a_service_can_cancel_nested_loads_and_still_release_their_resources() {
    let t = setup();
    let disconnected = Arc::new(AtomicBool::new(false));
    let signal = disconnected.clone();
    let cx = TaskContext::detached_with_cancel(&t.host, None, move || signal.load(SeqCst));
    let load = cx.for_project(t.project).part(0.1, 0.9);
    load.read(|_| Ok(())).unwrap();
    disconnected.store(true, SeqCst);
    assert_eq!(load.progress(1, 2).unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(load.edit::<()>(|_| panic!("cancelled edit")).unwrap_err().code, ErrorCode::Cancelled);
    load.uncancellable().edit(|_| Ok(())).unwrap();
    assert_eq!(cx.check().unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn progress_of_a_part() {
    let t = setup();
    let cx = TaskContext::detached(&t.host, None);
    assert_eq!(cx.project().unwrap_err().code, ErrorCode::Invalid);
    assert!(cx.for_project(t.project).part(0.5, 0.7).read(|_| Ok(())).is_ok());
}

#[test]
fn ids_are_never_given_twice() {
    let project = Project::new(ProjectId(1), Shared::default());
    assert_eq!(project.ids(3), 1..4);
    assert_eq!(project.new_id(), 4);
    assert_eq!(project.ids(0), 5..5);
}

#[test]
fn shared_values_are_snapshots() {
    let shared = Shared::default();
    let before = shared.get::<Settings>();
    assert!(Arc::ptr_eq(&before, &shared.get::<Settings>()));
    shared.update(|settings: &mut Settings| settings.limit = shared.get::<Settings>().limit + 3);
    assert_eq!((before.limit, shared.get::<Settings>().limit), (0, 3));
}

trait Names: Send + Sync {
    fn name(&self) -> &'static str;
}
struct Named(&'static str);
impl Names for Named {
    fn name(&self) -> &'static str {
        self.0
    }
}

#[test]
fn services_may_be_missing_or_many() {
    let shared = Shared::default();
    assert!(shared.service::<dyn Names>().is_none());
    shared.provide::<dyn Names>(Arc::new(Named("of the test")));
    let mut registry = Registry::default();
    registry.service::<dyn Names>(Arc::new(Named("one")));
    registry.service::<dyn Names>(Arc::new(Named("two")));
    let host = Host::new(shared, registry);
    let names: Vec<_> = host.shared.services::<dyn Names>().iter().map(|names| names.name()).collect();
    assert_eq!(names, ["one", "two", "of the test"]);
    assert_eq!(host.shared.service::<dyn Names>().unwrap().name(), "of the test");
}

#[test]
fn what_editors_registered() {
    let t = setup();
    assert_eq!(t.host.shared.editors().len(), 1);
    assert_eq!(t.host.shared.editor("test").unwrap().id(), "test");
    assert!(t.host.shared.editor("param").is_none());
    assert_eq!(t.host.shared.provider("param/row").err().unwrap().code, ErrorCode::NotFound);
    assert!(t.host.shared.decorators("param/row").is_empty());
}

#[test]
#[should_panic(expected = "registered twice")]
fn a_command_name_is_taken_once() {
    let mut registry = Registry::default();
    registry.module("sb-contract/a", |r| r.query("test/same", |_, (): ()| Ok(())));
    registry.module("sb-contract/b", |r| r.query("test/same", |_, (): ()| Ok(())));
}

#[test]
fn events_as_json() {
    let event = Event::ViewChanged(ViewChanged {
        project: ProjectId(2),
        editor: "param".to_owned(),
        view: 0,
        change: ViewChange::Selection,
    });
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        json!({ "kind": "view-changed", "project": 2, "editor": "param", "view": 0, "change": "Selection" })
    );
    assert_eq!(serde_json::to_value(Event::LocaleChanged).unwrap(), json!({ "kind": "locale-changed" }));
}

/// Tasks for the tests below, beside those of `setup`.
fn setup_with(register: impl FnOnce(&mut Registry)) -> (Arc<Host>, Arc<Mutex<Vec<Event>>>) {
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    registry.module("sb-contract/more", register);
    let host = Host::new(Shared::default(), registry);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    host.subscribe(Arc::new(move |event: &Event| sink.lock().push(event.clone())));
    (host, events)
}

fn start_app_task(host: &Arc<Host>, name: &str) -> TaskId {
    let answer = host.call(Call { name: name.to_owned(), project: None, args: Value::Null });
    serde_json::from_value(json_of(answer.unwrap())).unwrap()
}

#[test]
fn no_older_state_of_a_task_follows_its_end() {
    let (host, events) = setup_with(|r| {
        r.app_task("test/busy", |cx, (): ()| {
            for _ in 0..4 {
                let cx = cx.clone();
                std::thread::spawn(move || (0..50).for_each(|n| cx.title(n.to_string())));
            }
            Ok(())
        });
    });
    for _ in 0..100 {
        let task = start_app_task(&host, "test/busy");
        host.shared.tasks().wait(task).unwrap();
    }
    let mut ended = std::collections::HashSet::new();
    for event in events.lock().iter() {
        let Event::Task(info) = event else { continue };
        if info.state.is_finished() {
            ended.insert(info.id);
        }
        assert!(info.state.is_finished() || !ended.contains(&info.id), "{info:?}");
    }
}

#[test]
fn a_task_that_opened_a_project_ends_with_it() {
    let (sender, receiver) = channel();
    let sender = Mutex::new(sender);
    let (host, _) = setup_with(|r| {
        r.app_task("test/open-and-load", move |cx, (): ()| -> Result<()> {
            let project = cx.host().add_project(|_| Ok(()))?;
            sender.lock().send(project).unwrap();
            let loading = cx.for_project(project);
            loop {
                // As a loader that parses for long, without asking for the project
                loading.check()?;
                std::thread::yield_now();
            }
        });
    });
    let task = start_app_task(&host, "test/open-and-load");
    host.close_project(receiver.recv().unwrap(), |_| Ok(())).unwrap();
    assert_eq!(host.shared.tasks().wait(task).unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn a_sink_that_panics_costs_only_itself() {
    let t = setup();
    t.host.subscribe(Arc::new(|_: &Event| panic!("in a sink")));
    let after = Arc::new(Mutex::new(0));
    let counted = after.clone();
    t.host.subscribe(Arc::new(move |_: &Event| *counted.lock() += 1));
    assert_eq!(t.call("test/set", json!({ "newValue": 5 })).unwrap(), 1);
    assert_eq!(*after.lock(), 1);
    // More than there are workers: none of them is lost
    for _ in 0..40 {
        t.task("test/add", json!(0)).unwrap();
    }
}
