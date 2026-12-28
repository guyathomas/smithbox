use super::*;
use ops::{
    Added, AnimationName, BehaviorTemplate, CategoryAnimations, CategoryInputs, StateInputs, TemplateNumber,
    TemplateState,
};
use sb_contract::{ProjectId, ProjectType};
use sb_project::project_model::ProjectModel;

fn load(c: &ToolCall) -> ToolResult<(ProjectId, Vec<BehaviorTemplate>, Vec<String>)> {
    let (project, model, words) = c.read(|p| {
        havok::view(p, bank::BEHAVIOR)?;
        Ok((p.id, p.parts.get::<ProjectModel>()?.clone(), p.shared.get::<Localization>()))
    })?;
    let (templates, errors) = BehaviorTemplate::load_all(&model, &words);
    Ok((project, templates, errors))
}

fn number(n: &TemplateNumber) -> Value {
    json!({"default":n.default,"min":n.min,"max":n.max,"required":n.required.then_some(true)})
}

pub(super) fn list_behavior_templates(c: &ToolCall) -> ToolResult<Value> {
    let (_, templates, errors) = load(c)?;
    let rows=templates.iter().map(|t|{
        let state=t.is_state();
        let groups=t.groups.iter().map(|g|json!({"name":g.name,"description":g.description,"ids":g.ids.len(),"on":g.default})).collect::<Vec<_>>();
        json!({"name":t.name,"description":t.description,"kind":t.kind,"file":(!t.file.is_empty()).then_some(&t.file),
               "fromProject":t.is_from_project.then_some(true),"category":number(&t.category),
               "reference":(!state).then(|| number(&t.reference)),"offsetTypes":(!t.offset_types.is_empty()).then_some(&t.offset_types),
               "groups":(!groups.is_empty()).then_some(groups),"stateMachine":state.then_some(&t.state_machine),
               "firstId":state.then(||number(&t.id)),"count":state.then(||number(&t.count)),"step":state.then(||number(&t.step)),
               "notes":(!t.notes.is_empty()).then_some(&t.notes)})
    }).collect::<Vec<_>>();
    Ok(json!({"count":rows.len(),"templates":rows,"errors":(!errors.is_empty()).then_some(errors),
              "note":rows.is_empty().then_some("No templates for this game (only Elden Ring has built-in ones).")}))
}

/// Dry runs and edits use the exact same plan, computed against the live
/// graph in one project turn. Only the final answer is truncated.
struct Input<'a> {
    c: &'a ToolCall,
    t: &'a BehaviorTemplate,
    game: ProjectType,
    category: i64,
}

impl Input<'_> {
    fn integer(&self, key: &str, n: &TemplateNumber) -> ToolResult<i32> {
        let v = self.c.given_integer(key).unwrap_or(n.default);
        if !(n.min..=n.max).contains(&v) {
            return Err(ToolError::new(format!("{key} must be {} to {} for '{}'.", n.min, n.max, self.t.name)));
        }
        Ok(v)
    }

    fn states(&self, g: &Graph, op: Option<&mut BehaviorEdit>) -> ToolResult<(Value, Option<Added>)> {
        let c = self.c;
        let t = self.t;
        let b = g.behavior();
        let machine = b.find_machine(&t.state_machine).ok_or_else(|| {
            ToolError::new(format!("No state machine '{}', which '{}' is for.", t.state_machine, t.name))
        })?;
        let candidates = b.template_states(t, machine);
        let names = candidates.iter().take(20).map(|s| s.name.as_str()).collect::<Vec<_>>();
        let candidate = match c.trimmed("templateState") {
            Some(name) => candidates.iter().find(|s| s.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
                ToolError::new(format!("No template state '{name}'. Candidates: {}.", names.join(", ")))
            })?,
            None => TemplateState::usual(&candidates, self.category).ok_or_else(|| {
                ToolError::new(format!(
                    "No state in '{}' fits '{}' (a state matching its pattern, with a wildcard into it and a clip).",
                    t.state_machine, t.name
                ))
            })?,
        };
        let input = StateInputs {
            first: self.integer("firstId", &t.id)?,
            count: self.integer("count", &t.count)?,
            step: self.integer("step", &t.step)?,
            category: self.category,
        };
        // A project's template can itself be untrusted and give no upper
        // limit. Avoid expanding a tiny request into millions of copies.
        if input.count > 100_000 {
            return Err(ToolError::new("Plan at most 100000 states per request."));
        }
        let rows = b.plan_states(self.game, machine, candidate, &input);
        let adds = rows.iter().filter(|r| r.is_added()).count();
        let brief=rows.iter().take(200).map(|r|{
            let events=r.events.iter().map(|e|&e.name).collect::<Vec<_>>();
            let existing=r.events.iter().filter(|e|e.exists).map(|e|&e.name).collect::<Vec<_>>();
            json!({"id":r.animation,"state":r.name,"animation":r.animation_name,"status":if r.exists{"Exists"}else{"Add"},
                   "events":events,"existingEvents":(!existing.is_empty()).then_some(existing),"idUsedBy":(r.users>0).then_some(r.users)})
        }).collect::<Vec<_>>();
        let plan = json!({"templateState":candidate.name,"candidates":(names.len()>1).then_some(names),"toAdd":adds,"rows":brief});
        let made = if let Some(op) = op {
            if adds == 0 {
                return Err(ToolError::new("The plan adds nothing: every state exists already."));
            }
            Some(op.add_states(candidate, &rows, self.category))
        } else {
            None
        };
        Ok((plan, made))
    }

    fn clips(&self, g: &Graph, reference: i32, op: Option<&mut BehaviorEdit>) -> ToolResult<(Value, Option<Added>)> {
        let t = self.t;
        let specified = self.c.value("groups").as_array().filter(|a| !a.is_empty());
        let groups = if let Some(array) = specified {
            array
                .iter()
                .map(|s| {
                    let name = s.as_str().unwrap_or_default().trim();
                    t.groups.iter().position(|g| g.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
                        ToolError::new(format!(
                            "'{}' has no group '{name}'. Groups: {}.",
                            t.name,
                            t.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")
                        ))
                    })
                })
                .collect::<ToolResult<Vec<_>>>()?
        } else {
            t.groups.iter().enumerate().filter_map(|(i, g)| g.default.then_some(i)).collect()
        };
        let animations = if self.c.flag("fromReference") == Some(true) {
            if reference < 0 {
                return Err(ToolError::new("fromReference needs a reference category."));
            }
            CategoryAnimations::Reference
        } else {
            CategoryAnimations::Groups(groups)
        };
        let inputs = CategoryInputs {
            category: self.category,
            reference: (reference >= 0).then_some(i64::from(reference)),
            animations,
        };
        let rows = g.behavior().plan_category(self.game, t, &inputs);
        let adds = rows.iter().flat_map(|r| r.adds()).count();
        let mut by_status = std::collections::BTreeMap::<String, usize>::new();
        for r in &rows {
            *by_status.entry(format!("{:?}", r.status)).or_default() += 1;
        }
        let brief=rows.iter().take(300).map(|r|{
            let selectors=r.targets.iter().map(|s|{
                let mut name=g.reference(&s.selector);
                if s.has_clip { name.push_str(" (has it)"); }
                name
            }).collect::<Vec<_>>();
            json!({"animation":r.name,"group":r.group,"status":r.status,"selectors":(!selectors.is_empty()).then_some(selectors)})
        }).collect::<Vec<_>>();
        let plan = json!({"toAdd":adds,"byStatus":by_status,"rows":brief});
        let made = if let Some(op) = op {
            if adds == 0 {
                return Err(ToolError::new(
                    "The plan adds nothing: every selector has the clip already, or none matches.",
                ));
            }
            Some(op.add_category(&rows, self.category))
        } else {
            None
        };
        Ok((plan, made))
    }
}

fn plan(
    c: &ToolCall,
    t: &BehaviorTemplate,
    file: &File,
    p: &Project,
    op: Option<&mut BehaviorEdit>,
) -> ToolResult<Value> {
    let g = Graph::new(p, file)?;
    let game = sb_core::app_host::descriptor(p)?.project_type;
    let mut input = Input { c, t, game, category: 0 };
    input.category = i64::from(input.integer("category", &t.category)?);
    let max = AnimationName::last_category(game);
    if !(0..=max).contains(&input.category) {
        return Err(ToolError::new(format!("category must be 0 to {max}.")));
    }
    let reference = c.given_integer("reference").unwrap_or(t.reference.default);
    let (plan, added) = if t.is_state() { input.states(&g, op)? } else { input.clips(&g, reference, op)? };
    let errors = added
        .as_ref()
        .map(|a| a.errors.iter().take(10).map(|e| &e.message).collect::<Vec<_>>())
        .filter(|e| !e.is_empty());
    if let Some(Added { count: 0, .. }) = &added {
        return Err(ToolError::new(
            errors
                .as_ref()
                .and_then(|e| e.first())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "The plan could not be applied.".into()),
        ));
    }
    Ok(json!({"binder":file.binder,"file":file.name,"template":t.name,"kind":if t.is_state(){"State"}else{"Category"},
              "category":input.category,"reference":(!t.is_state()).then_some(reference),"applied":added.is_some(),
              "added":added.as_ref().map(|a|a.count),"errors":errors,"plan":plan}))
}

pub(super) fn apply_behavior_template(c: &ToolCall) -> ToolResult<Value> {
    let apply = c.flag("apply") == Some(true);
    if apply {
        c.require_edits()?;
    }
    let (project, templates, _) = load(c)?;
    let name = c.text("template").trim();
    let t = templates
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| ToolError::new(format!("No template '{name}'. Use list_behavior_templates.")))?;
    let missing = || ToolError::new(format!("'{}' is for any file: give binder and file.", t.name));
    let default = (!t.file.is_empty()).then_some(t.file.as_str());
    let binder = c
        .trimmed("binder")
        .or_else(|| {
            default.map(|file| {
                let name = bank::file_name(file);
                name.rsplit_once('.').map(|(name, _)| name).unwrap_or(name)
            })
        })
        .ok_or_else(missing)?;
    let explicit = c.trimmed("file");
    let path = explicit.or(default).ok_or_else(missing)?;
    let file = File::find(c, Category::Behavior, binder, path, explicit.is_none())?;
    if file.project != project {
        return Err(ToolError::new("The project changed. Please try again."));
    }
    if !apply {
        return c.read_at(project, |p| plan(c, t, &file, p, None));
    }
    let cx = TaskContext::detached(c.host(), Some(project));
    let companion = ops::open_character_file(&cx, file.doc).map_err(refused)?;
    change_at(c, project, |p| {
        let mut edit = BehaviorEdit::new(p, file.doc, companion).map_err(refused)?;
        let reply = plan(c, t, &file, p, Some(&mut edit))?;
        let action = edit
            .finish(Description::new("Apply behavior template"))
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("The edit could not be made."))?;
        p.execute(history(p)?, Box::new(action)).map_err(refused)?;
        Ok(reply)
    })
}
