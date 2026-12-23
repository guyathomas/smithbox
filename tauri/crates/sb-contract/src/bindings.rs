//! Writes the TypeScript of the commands to `ui/src/bindings`, and checks in tests that it is up to date.

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::path::PathBuf;

use ts_rs::{Config, TypeVisitor, TS};

use crate::registry::{Args, CommandKind, Output, Registry};
use crate::{edit, editor, error, event, list, props, services, task, timeline};

/// What a command looks like in TypeScript.
pub(crate) struct Declaration {
    name: &'static str,
    kind: CommandKind,
    args: String,
    result: String,
    types: fn(&mut Types),
}

impl Declaration {
    pub(crate) fn new<A: Args, R: Output>(name: &'static str, kind: CommandKind) -> Self {
        let cfg = Config::default();
        let types = |types: &mut Types| {
            types.add::<A>();
            types.add::<R>();
        };
        Self { name, kind, args: A::name(&cfg), result: R::name(&cfg), types }
    }
}

/// The declarations of types by name, with those of the types inside them.
#[derive(Default)]
pub(crate) struct Types {
    seen: HashSet<TypeId>,
    declared: BTreeMap<String, String>,
}

impl Types {
    fn add<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        let cfg = Config::default();
        // Only types with #[derive(TS)] have a file of their own; numbers, lists and the like have no declaration
        if T::output_path().is_some() {
            let text = format!("export {}", T::decl(&cfg));
            let text = T::docs().map_or(text.clone(), |docs| format!("{}\n{text}", docs.trim_end()));
            let name = T::ident(&cfg);
            let old = self.declared.insert(name.clone(), text.clone());
            assert!(old.is_none_or(|old| old == text), "two different types are called {name}");
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

impl TypeVisitor for Types {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        self.add::<T>();
    }
}

/// The types that crates share. They are in `contract.ts`; the other files import them.
fn contract_types() -> Types {
    let mut types = Types::default();
    types.add::<error::AppError>();
    types.add::<event::Event>();
    types.add::<edit::Changes>();
    types.add::<edit::Description>();
    types.add::<edit::StepId>();
    types.add::<editor::Availability>();
    types.add::<editor::SaveReport>();
    types.add::<editor::SaveScope>();
    types.add::<list::ListInfo>();
    types.add::<list::ListWindow>();
    types.add::<props::Choice>();
    types.add::<props::PropertyColumn>();
    types.add::<props::PropertyEdit>();
    types.add::<props::PropertyRow>();
    types.add::<props::Target>();
    types.add::<services::used_by::Use>();
    types.add::<task::TaskInfo>();
    types.add::<timeline::Bar>();
    types.add::<timeline::Drag>();
    types.add::<timeline::Mark>();
    types.add::<timeline::Picked>();
    types.add::<timeline::Row>();
    types.add::<timeline::Window>();
    types
}

const HEADER: &str =
    "// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.\n\n";

fn contract_file() -> String {
    let declared: Vec<_> = contract_types().declared.into_values().collect();
    format!("{HEADER}{}\n", declared.join("\n\n"))
}

/// The file of a module, or `None` if it has no commands.
fn module_file(registry: &Registry, module: &str) -> Option<String> {
    let commands = registry.declarations(module).filter(|commands| !commands.is_empty())?;
    let shared = contract_types().declared;
    let mut types = Types::default();
    commands.iter().for_each(|command| (command.types)(&mut types));

    let mut imported = Vec::new();
    let mut own = Vec::new();
    for (name, text) in types.declared {
        match shared.get(&name) {
            Some(other) if *other == text => imported.push(name),
            Some(_) => panic!("{name} is the name of a type of sb-contract, but not that type"),
            None => own.push(text),
        }
    }

    let mut out = HEADER.to_owned();
    if !imported.is_empty() {
        writeln!(out, "import type {{ {} }} from '../contract'\n", imported.join(", ")).unwrap();
    }
    for text in own {
        writeln!(out, "{text}\n").unwrap();
    }
    out.push_str("/** What `$lib/api` needs to know to keep calls in order. */\nexport const kinds = {\n");
    for command in commands {
        writeln!(out, "  '{}': '{}',", command.name, kind_name(command.kind)).unwrap();
    }
    out.push_str("} as const\n\ndeclare module '$lib/api' {\n");
    for interface in ["ProjectCommands", "ProjectTasks", "AppCommands", "AppTasks"] {
        let mut members = commands.iter().filter(|command| interface_name(command.kind) == interface).peekable();
        if members.peek().is_some() {
            writeln!(out, "  interface {interface} {{").unwrap();
            for Declaration { name, args, result, .. } in members {
                writeln!(out, "    '{name}': {{ args: {args}; result: {result} }}").unwrap();
            }
            out.push_str("  }\n");
        }
    }
    out.push_str("}\n");
    Some(out)
}

fn interface_name(kind: CommandKind) -> &'static str {
    match kind {
        CommandKind::Query | CommandKind::Edit => "ProjectCommands",
        CommandKind::Task => "ProjectTasks",
        CommandKind::AppQuery | CommandKind::AppEdit => "AppCommands",
        CommandKind::AppTask => "AppTasks",
    }
}

fn kind_name(kind: CommandKind) -> &'static str {
    match kind {
        CommandKind::Query | CommandKind::AppQuery => "query",
        CommandKind::Edit | CommandKind::AppEdit => "edit",
        CommandKind::Task | CommandKind::AppTask => "task",
    }
}

/// For the test every module has: `assert_bindings("ed-param/bank", bank::register)`. Fails when the committed
/// TypeScript of the module isn't what its commands need, or writes it if `UPDATE_BINDINGS` is set.
#[track_caller]
pub fn assert_bindings(module: &'static str, register: impl FnOnce(&mut Registry)) {
    let mut registry = Registry::default();
    registry.module(module, register);
    assert_file(&format!("{module}.ts"), module_file(&registry, module));
}

/// The same for the types of this crate.
#[track_caller]
pub fn assert_contract_bindings() {
    assert_file("contract.ts", Some(contract_file()));
}

#[track_caller]
fn assert_file(name: &str, expected: Option<String>) {
    for text in expected.iter() {
        // JSON.parse would round it, so 64-bit values and hashes cross as text (backend.md §4.6)
        assert!(!text.contains("bigint"), "{name} has a 64-bit number. Send it as text");
    }
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/src/bindings")).join(name);
    let found = std::fs::read_to_string(&path).ok().map(|text| text.replace("\r\n", "\n"));
    if found == expected {
        return;
    }
    let update = std::env::var_os("UPDATE_BINDINGS").is_some();
    match expected {
        Some(text) if update => {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        Some(_) => panic!("ui/src/bindings/{name} is out of date: UPDATE_BINDINGS=1 cargo test -p <crate>"),
        None => panic!("ui/src/bindings/{name} is there, but the module has no commands"),
    }
}
