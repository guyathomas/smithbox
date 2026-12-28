//! Runs a script (`MassParamEditRegex.cs`). What a command does is worked out as a whole before it is done, and it is done
//! before the next command is read.

use std::borrow::Cow;
use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use sb_contract::{Action, AppError, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::{parse_integer, DetachedRow, Value};
use sb_project::project_model::names::culture_order;
use sb_settings::localization::Argument as Word;
use sb_settings::Localization;

use super::arguments::Argument;
use super::copies::{EditCopies, EditedCopy};
use super::operations::{check_field, invalid, Work};
use super::script::{commands, Reader, Rows, Target};
use super::{Outcome, ParamStats};
use crate::bank::ParamDoc;
use crate::edit_core::{Clipboard, FieldEdit, IfTaken, InsertRows, NewNames, ParamField, Place, SetFields, HISTORY};
use crate::search_engine::{
    help, CommandHelp, FieldSearch, GivenRowSearch, GivenRows, ParamSearch, PreparedFields, RowRef, RowSearch,
    SearchContext, SearchKind, VarSearch, Variables,
};

/// As many as a param can have.
const MOST_COPIES: usize = u16::MAX as usize;

/// What a script did.
pub(super) struct Done {
    pub changed: usize,
    /// The one with the most changes first.
    pub params: Vec<ParamStats>,
    /// The messages of searches that failed.
    pub warnings: IndexSet<String>,
    /// The params with fields that were left out, because the param that their values come from is of another version and
    /// doesn't have them.
    pub other_versions: IndexSet<String>,
}

/// Why a script stopped.
pub(super) enum Stop {
    Failed {
        outcome: Outcome,
        text: String,
        /// Something was changed before, which has to be undone.
        has_changed: bool,
    },
    /// Nothing can run: there is no such view, or no params are loaded.
    Error(AppError),
}

/// Why a command failed.
struct Failure {
    outcome: Outcome,
    text: String,
}

type Step<T> = std::result::Result<T, Failure>;

pub(super) fn run(
    project: &mut Project,
    view: u32,
    script: &str,
    keep_running: impl Fn() -> bool,
) -> std::result::Result<Done, Stop> {
    SearchContext::new(project, view).map_err(Stop::Error)?;
    let words = project.shared.get::<Localization>();
    let mut run = Run::default();
    let mut has_changed = false;
    for (line, text) in commands(script) {
        if !keep_running() {
            return Err(Stop::Error(AppError::cancelled()));
        }
        let changed = run.command(project, view, line, text).map_err(Stop::Error)?;
        let done = changed
            .and_then(|changed| changed.put(project, &mut has_changed).map_err(|error| on_line(&words, line, &error)));
        if let Err(Failure { outcome, text: why }) = done {
            let command: [&dyn Word; 2] = [&line, &on_one_line(text, 200)];
            let command = words.format("PARAM_MassEdit_Result_Failing_Command", &command);
            return Err(Stop::Failed { outcome, text: format!("{why}\n{command}"), has_changed });
        }
    }
    if !keep_running() {
        return Err(Stop::Error(AppError::cancelled()));
    }
    Ok(run.done())
}

/// Cut off after so many characters.
pub(super) fn on_one_line(script: &str, most: usize) -> String {
    let breaks = ['\n', '\r', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];
    let line = script.trim().replace("\r\n", " ").replace(breaks, " ");
    match line.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line,
    }
}

fn on_line(words: &Localization, line: usize, error: &AppError) -> Failure {
    let text = words.format("PARAM_MassEdit_Result_Error_On_Line", &[&line, &error.message]);
    Failure { outcome: Outcome::OperationError, text }
}

/// What a command changes.
#[derive(Default)]
struct Changed {
    fields: Vec<FieldEdit>,
    /// By their index on the clipboard.
    copies: IndexMap<usize, EditedCopy>,
    pasted: IndexMap<DocId, Vec<DetachedRow>>,
    clipboard: Option<Clipboard>,
    variables: Option<Variables>,
}

impl Changed {
    fn put(self, project: &mut Project, has_changed: &mut bool) -> Result<()> {
        let mut actions: Vec<Box<dyn Action>> = Vec::new();
        if let Some(action) = SetFields::new(project, self.fields)? {
            actions.push(Box::new(action));
        }
        if let (false, Some(param)) =
            (self.copies.is_empty(), project.parts.get::<Clipboard>().ok().and_then(|c| c.param))
        {
            actions.push(Box::new(EditCopies { param, rows: self.copies.into_values().collect() }));
        }
        for (doc, rows) in self.pasted {
            actions.push(Box::new(InsertRows::new(doc, rows, Place::ById(IfTaken::Replace), NewNames::Keep)));
        }
        for action in actions {
            project.execute(HISTORY, action)?;
            *has_changed = true;
        }
        if let Some(clipboard) = self.clipboard {
            project.parts.insert(clipboard);
        }
        if let Some(variables) = self.variables {
            project.parts.insert(variables);
        }
        Ok(())
    }
}

/// What was changed in a param.
#[derive(Default)]
struct Stats {
    /// A row by its id. A copy by its index, and by how often others were copied before it.
    rows: HashSet<(usize, usize)>,
    fields: usize,
    added: usize,
}

#[derive(Default)]
struct Run {
    stats: IndexMap<String, Stats>,
    warnings: IndexSet<String>,
    other_versions: IndexSet<String>,
    /// How often rows were copied.
    copied: usize,
}

impl Run {
    fn command(&mut self, project: &Project, view: u32, line: usize, text: &str) -> Result<Step<Changed>> {
        let cx = SearchContext::with_modified_filter(project, view)?;
        let mut worker = Worker { run: self, project, view, line, cx: &cx, changed: Changed::default() };
        let done = worker.work(text);
        let changed = worker.changed;
        self.copied += usize::from(changed.clipboard.is_some());
        Ok(done.map(|()| changed))
    }

    fn stats(&mut self, param: &str) -> &mut Stats {
        if !self.stats.contains_key(param) {
            self.stats.insert(param.to_owned(), Stats::default());
        }
        &mut self.stats[param]
    }

    /// What a search found. That is nothing when it failed, as a script for many params can meet some without its fields.
    fn found<T: Default>(&mut self, result: Result<T>) -> T {
        result.unwrap_or_else(|error| {
            self.warnings.insert(error.message);
            T::default()
        })
    }

    fn done(self) -> Done {
        let of_param = |(param, stats): (String, Stats)| ParamStats {
            param,
            rows: stats.rows.len(),
            fields: stats.fields,
            added: stats.added,
        };
        let mut params: Vec<_> = self.stats.into_iter().map(of_param).collect();
        let changes = |stats: &ParamStats| stats.fields + stats.added;
        params.sort_by(|a, b| changes(b).cmp(&changes(a)).then_with(|| culture_order(&a.param, &b.param)));
        let changed = params.iter().map(changes).sum();
        Done { changed, params, warnings: self.warnings, other_versions: self.other_versions }
    }
}

/// Works out what one command changes.
struct Worker<'a> {
    run: &'a mut Run,
    project: &'a Project,
    view: u32,
    line: usize,
    cx: &'a SearchContext<'a>,
    changed: Changed,
}

impl<'a> Worker<'a> {
    fn work(&mut self, text: &str) -> Step<()> {
        let (cx, line) = (self.cx, self.line);
        let words = &*cx.texts;
        let wrong = |text| Failure { outcome: Outcome::ParseError, text };
        let reader = Reader { words, line, filters: &|kind| filters(cx, kind) };
        let command = reader.read(text).map_err(wrong)?;
        let args = command.args.iter().map(|arg| Argument::read(cx, arg)).collect::<Result<Vec<_>>>();
        let args =
            args.map_err(|error| wrong(words.format("PARAM_MassEdit_Result_Error_Unknown", &[&line, &error.message])))?;
        if args.len() != command.operation.args.len() {
            return Err(wrong(reader.wrong_count(&command)));
        }
        let mut operation = Operation { name: command.operation.name, args: &args, last: None };
        match &command.target {
            Target::Global => self.global(&operation).map_err(|error| on_line(words, line, &error)),
            Target::Vars(filter) => self.variables(filter, &operation).map_err(|error| on_line(words, line, &error)),
            Target::Rows(rows) => self.rows(rows, None, &mut operation),
            Target::Fields(rows, fields) => self.rows(rows, Some(fields), &mut operation),
        }
    }

    fn global(&mut self, operation: &Operation) -> Result<()> {
        let args = operation.args_alone(self.cx)?;
        match (operation.name, args.as_slice()) {
            ("clear", _) => self.changed.clipboard = Some(Clipboard::default()),
            (_, [name, value]) => {
                let text = Value::Text(value.clone());
                let value =
                    parse_integer(value).map(Value::I32).or_else(|_| text.to_f64().map(Value::F64)).unwrap_or(text);
                let mut variables = self.cx.variables.cloned().unwrap_or_default();
                variables.0.insert(name.clone(), value);
                self.changed.variables = Some(variables);
            }
            _ => self.changed.variables = Some(Variables::default()),
        }
        Ok(())
    }

    fn variables(&mut self, filter: &str, operation: &Operation) -> Result<()> {
        let args = operation.args_alone(self.cx)?;
        let names = self.run.found(VarSearch::parse(filter, false).run(self.cx));
        let mut variables = self.cx.variables.cloned().unwrap_or_default();
        for name in names {
            if let Some(value) = variables.0.get_mut(&name) {
                *value = Work::new(operation.name, &args, &self.cx.texts)?.on(value, &self.cx.texts)?;
            }
        }
        self.changed.variables = Some(variables);
        Ok(())
    }

    /// Does something with the rows, or with some of their fields.
    fn rows(&mut self, rows: &Rows, fields: Option<&String>, operation: &mut Operation) -> Step<()> {
        let cx = self.cx;
        match rows {
            Rows::Given(filter) => {
                let selected = GivenRows::selected(self.project, self.view);
                let mut selected = selected.map_err(|error| on_line(&cx.texts, self.line, &error))?;
                if selected.is_none() && filter.split(' ').next() == Some("selection") {
                    let error = AppError::invalid(cx.texts.get("PARAM_ME_Error_Nothing_Shown"));
                    return Err(on_line(&cx.texts, self.line, &error));
                }
                if let Some(selected) = &mut selected {
                    selected.rows.sort_by_key(|row| row.index);
                }
                let found = GivenRowSearch::parse(filter, false).run(cx, selected, GivenRows::copied(self.project));
                for given in self.run.found(found) {
                    self.rows_of(0, given.doc, given.rows, fields, operation)?;
                }
            }
            Rows::Of { params, rows } => {
                let docs = self.run.found(ParamSearch::parse(params, false).run_in(cx));
                let docs = docs.iter().filter_map(|doc| cx.banks.doc(*doc)).enumerate();
                // Fields of other projects can't be changed. Their rows can be copied
                let is_ours = |doc: &ParamDoc| fields.is_none() || cx.banks.primary.docs().any(|own| own.id == doc.id);
                let (docs, others) = docs.partition::<Vec<_>, _>(|(_, doc)| is_ours(doc));
                if docs.is_empty() && !others.is_empty() {
                    let error = AppError::invalid(cx.texts.get("PARAM_ME_Error_Other_Project"));
                    return Err(on_line(&cx.texts, self.line, &error));
                }
                let search = RowSearch::parse(rows, false);
                for (index, doc) in docs {
                    let rows = self.run.found(search.run_on(cx, doc, RowRef::all(doc)));
                    self.rows_of(index, doc, rows, fields, operation)?;
                }
            }
        }
        Ok(())
    }

    /// The same for rows of one param.
    fn rows_of(
        &mut self,
        index: usize,
        doc: &'a ParamDoc,
        rows: Vec<RowRef<'a>>,
        fields: Option<&String>,
        operation: &mut Operation,
    ) -> Step<()> {
        let Some(first) = rows.first() else { return Ok(()) };
        let (cx, line) = (self.cx, self.line);
        let fail = |error: AppError| on_line(&cx.texts, line, &error);
        let args = operation.args;
        let args = args.iter().map(|arg| arg.in_param(cx, index, Some(doc))).collect::<Result<Vec<_>>>();
        let args = args.map_err(fail)?;
        let fields = fields.map(|fields| self.fields(fields, doc, *first));
        for (index, row) in rows.into_iter().enumerate() {
            let args = args.iter().map(|arg| arg.in_row(cx, index, Some(row))).collect::<Result<Vec<_>>>();
            let args = args.map_err(fail)?;
            let at = |index, field| {
                let args = args.iter().map(|arg| arg.in_field(cx, index, field));
                args.collect::<Result<Option<Vec<_>>>>().map_err(fail)
            };
            let found = match &fields {
                None => {
                    self.row(row, operation.name, &at(0, None)?.unwrap_or_default()).map_err(fail)?;
                    continue;
                }
                Some(Fields::Same(fields)) => Cow::Borrowed(fields),
                Some(Fields::Of(fields)) => Cow::Owned(self.run.found(fields.run(row))),
            };
            for (index, field) in found.iter().enumerate() {
                let Some(args) = at(index, Some(field))? else {
                    self.run.other_versions.insert(doc.name.clone());
                    continue;
                };
                self.field(row, *field, operation, &args)?;
            }
        }
        Ok(())
    }

    fn fields(&mut self, text: &str, doc: &'a ParamDoc, row: RowRef<'a>) -> Fields<'a> {
        let fields = FieldSearch::parse(text, false).prepare(self.cx, doc);
        match self.run.found(fields.map(Some)) {
            Some(fields) if looks_at_values(text) => Fields::Of(fields),
            Some(fields) => Fields::Same(self.run.found(fields.run(row))),
            None => Fields::Same(Vec::new()),
        }
    }

    fn field(&mut self, row: RowRef, field: ParamField, operation: &mut Operation, args: &[Cow<str>]) -> Step<()> {
        let words = &*self.cx.texts;
        let old = row.value(&field).map_err(|error| on_line(words, self.line, &error))?;
        let new = operation.with(args, words).and_then(|work| work.on(&old, words));
        let new = new.and_then(|new| check_field(&field, &new, words).map(|()| new));
        let new = new.map_err(|error| {
            let name = field.name(row.doc.param());
            let args = args.join(" ");
            let (key, name): (_, &[&dyn Word]) = match field {
                ParamField::Id => ("ID", &[]),
                ParamField::Name => ("Name", &[]),
                ParamField::Column(_) => ("Field", &[&name]),
            };
            let args = [&[&operation.name as &dyn Word, &args], name, &[&error.message, &self.line]].concat();
            let text = words.format(&format!("PARAM_MassEdit_Result_Error_Invalid_Cell_Op_{key}"), &args);
            Failure { outcome: Outcome::OperationError, text }
        })?;
        if new == old {
            return Ok(());
        }
        let row_key = match row.uid() {
            Some(uid) => {
                self.changed.fields.push(FieldEdit { row: uid, field, value: new });
                (0, uid as usize)
            }
            None => {
                let index = self.edit_copy(row, field, &new).map_err(|error| on_line(words, self.line, &error))?;
                (self.run.copied + 1, index)
            }
        };
        let stats = self.run.stats(&row.doc.name);
        stats.fields += 1;
        stats.rows.insert(row_key);
        Ok(())
    }

    /// Gives its index on the clipboard.
    fn edit_copy(&mut self, row: RowRef, field: ParamField, value: &Value) -> Result<usize> {
        let copies = &self.project.parts.get::<Clipboard>()?.rows;
        let copy = row.copy.and_then(|copy| Some((copies.element_offset(copy)?, copy)));
        let (index, copy) = copy.ok_or_else(|| AppError::internal("The row is in no param and not copied"))?;
        let edited = self.changed.copies.entry(index);
        let edited = edited.or_insert_with(|| EditedCopy { index, now: copy.clone(), next: copy.clone() });
        match field {
            ParamField::Id => edited.next.id = value.to_i32()?,
            ParamField::Name => edited.next.name = Some(value.to_string()),
            ParamField::Column(column) => {
                column.write(&mut edited.next.data, row.doc.param().big_endian, value)?;
            }
        }
        Ok(index)
    }

    /// `copy`, `copyN` and `paste`
    fn row(&mut self, row: RowRef, operation: &str, args: &[Cow<str>]) -> Result<()> {
        let words = &*self.cx.texts;
        let name = &row.doc.name;
        let error = || invalid(words, "PARAM_RowOp_Copy_Error_Locate_Param_Key", name);
        let doc = self.cx.banks.primary.get(name).ok_or_else(error)?;
        let copy = match (row.copy, row.index) {
            (None, Some(index)) => row.doc.param().copy_row(index)?,
            (copy, _) => copy.cloned().ok_or_else(error)?,
        };
        // Those of a param of another version can have another size
        let copy = copy.resized(doc.param().row_size().unwrap_or(0));
        if operation == "paste" {
            self.changed.pasted.entry(doc.id).or_default().push(copy);
            self.run.stats(name).added += 1;
            return Ok(());
        }
        let count = match args {
            [count] => Work::Set(count.to_string()).on(&Value::U32(0), words)?.to_u32()? as usize,
            _ => 1,
        };
        let clipboard = self.changed.clipboard.get_or_insert_default();
        if clipboard.param != Some(doc.id) {
            *clipboard = Clipboard { param: Some(doc.id), rows: Vec::new() };
        }
        let all = clipboard.rows.len() + count;
        if all > MOST_COPIES {
            return Err(AppError::invalid(words.format("PARAM_ME_Error_Too_Many_Copies", &[&all, &MOST_COPIES])));
        }
        clipboard.rows.extend(std::iter::repeat_n(copy, count));
        Ok(())
    }
}

/// The fields that a search finds in the rows of a param.
enum Fields<'a> {
    Same(Vec<ParamField>),
    Of(PreparedFields<'a>),
}

/// Whether a search can find other fields in another row, because it doesn't only look at names and types.
fn looks_at_values(fields: &str) -> bool {
    let is_by_value = |help: &CommandHelp| help.kind == SearchKind::Fields && !matches!(help.name, "" | "sftype");
    let by_value: Vec<_> = help().into_iter().filter(is_by_value).map(|help| help.name).collect();
    fields.split("&&").any(|condition| {
        let condition = condition.trim();
        let name = condition.strip_prefix('!').unwrap_or(condition).split(' ').next();
        name.is_some_and(|name| by_value.contains(&name))
    })
}

/// The operation of a command.
struct Operation<'a> {
    name: &'static str,
    args: &'a [Argument],
    /// The arguments are mostly the same for all rows.
    last: Option<(Vec<String>, Work)>,
}

impl Operation<'_> {
    /// The arguments, for an operation that isn't about rows.
    fn args_alone(&self, cx: &SearchContext) -> Result<Vec<String>> {
        let alone = |arg: &Argument| {
            let arg = arg.in_param(cx, 0, None)?.in_row(cx, 0, None)?;
            Ok(arg.in_field(cx, 0, None)?.unwrap_or_default().into_owned())
        };
        self.args.iter().map(alone).collect()
    }

    fn with(&mut self, args: &[Cow<str>], words: &Localization) -> Result<&Work> {
        let last = match self.last.take() {
            Some(last) if last.0 == args => last,
            _ => {
                let args: Vec<_> = args.iter().map(|arg| arg.to_string()).collect();
                let work = Work::new(self.name, &args, words)?;
                (args, work)
            }
        };
        Ok(&self.last.insert(last).1)
    }
}

/// Lists the filters of a search, for a message.
fn filters(cx: &SearchContext, kind: SearchKind) -> String {
    let has_others = !cx.banks.others.is_empty();
    let filters = help().into_iter().filter(|help| help.kind == kind && (has_others || !help.for_others));
    let names = filters.map(|help| match help.name {
        "" => cx.texts.format("PARAM_SE_CommandsForHelp_Default_Args", &[&help.args.len()]),
        name => cx.texts.format("PARAM_SE_CommandsForHelp_Args", &[&name, &help.args.len()]),
    });
    names.collect::<Vec<_>>().join(", ")
}
