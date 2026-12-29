//! Read a FLVER without displacing the user's selection. A property
//! change first shows that model in the active Model Editor view, then
//! rechecks the same document and view before touching its history.
mod catalog;
mod check;
mod show;

use super::*;
use check::check_model;
use ed_model::{
    model_core::{self, ModelBank, ModelContainer, ModelList, ModelViews, ObjectKind},
    model_edits::{EditFields, FieldEdit},
};
use sb_assets::flver::flver2::Flver2;
use sb_edit::Edit;
use show::{get_model, PartList};

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("models", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "models"
    }
    fn id(&self) -> &'static str {
        model_core::EDITOR
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        view(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(model_core::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("model", "model file(s)")
    }
}

fn bank(p: &Project) -> ToolResult<&ModelBank> {
    p.parts.get().map_err(|_| ToolError::new("The Model Editor is not enabled for this project."))
}
pub(super) fn view(p: &Project) -> ToolResult<u32> {
    bank(p)?;
    let views = p.parts.get::<ModelViews>()?;
    let v = views.active();
    views.get(v).map_err(|_| ToolError::new("The Model Editor has no open view."))?;
    Ok(v)
}

fn category(kind: &str) -> ToolResult<ModelList> {
    Ok(match kind.to_ascii_lowercase().as_str() {
        "character" | "characters" | "chr" => ModelList::Characters,
        "asset" | "assets" | "object" | "objects" => ModelList::Assets,
        "part" | "parts" => ModelList::Parts,
        "mappiece" | "mappieces" | "map" => ModelList::MapPieces,
        "collision" | "collisions" => ModelList::Collisions,
        _ => {
            return Err(ToolError::new(format!(
                "Unknown kind '{kind}'. Use one of: character, asset, part, mappiece, collision."
            )))
        }
    })
}

fn container<'a>(p: &'a Project, file: &str) -> ToolResult<&'a ModelContainer> {
    let file = file.trim();
    if file.is_empty() {
        return Err(ToolError::new("A model file is required (e.g. c1000). Use list_models."));
    }
    let path = file.replace('\\', "/");
    let mut matches = bank(p)?.containers().filter(|entry| {
        entry.name.eq_ignore_ascii_case(file)
            || entry.path.relative().eq_ignore_ascii_case(path.trim_start_matches('/'))
    });
    let first =
        matches.next().ok_or_else(|| ToolError::new(format!("Model file '{file}' not found. Use list_models.")))?;
    if matches.next().is_some() {
        return Err(ToolError::new(format!(
            "Model file '{file}' is ambiguous. Pass its path from list_models as 'file'."
        )));
    }
    Ok(first)
}

struct File {
    project: ProjectId,
    view: u32,
    id: u32,
    path: String,
    name: String,
    models: Vec<String>,
}
impl File {
    fn read(c: &ToolCall) -> ToolResult<Self> {
        let (project, view, id, path, name) = c.read(|p| {
            let v = view(p)?;
            let entry = container(p, c.text("file"))?;
            Ok((p.id, v, entry.id, entry.path.relative().to_owned(), entry.name.clone()))
        })?;
        let models = model_core::models_in(&TaskContext::detached(c.host(), Some(project)), id).map_err(refused)?;
        Ok(Self { project, view, id, path, name, models })
    }
    fn check(&self, p: &Project) -> ToolResult<()> {
        current(p, self.project)?;
        let current = bank(p)?.container(self.id)?;
        if current.name != self.name || current.path.relative() != self.path || view(p)? != self.view {
            return Err(ToolError::new("The active Model Editor view or file changed."));
        }
        Ok(())
    }
    fn state(&self, p: &Project, name: &str) -> ToolResult<(Option<bool>, Option<bool>)> {
        let doc = bank(p)?.find(self.id, name);
        Ok((doc.is_some().then_some(true), doc.is_some_and(|d| p.documents().is_unsaved(d.id)).then_some(true)))
    }
}

fn list_models(c: &ToolCall) -> ToolResult<Value> {
    if c.trimmed("file").is_some() {
        let file = File::read(c)?;
        return c.read_at(file.project, |p| {
            file.check(p)?;
            let models = file
                .models
                .iter()
                .map(|model| {
                    let (loaded, modified) = file.state(p, model)?;
                    Ok(json!({"model":model,"loaded":loaded,"modified":modified}))
                })
                .collect::<ToolResult<Vec<_>>>()?;
            Ok(json!({"file":file.name,"path":file.path,"models":models}))
        });
    }
    let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
    let kind = c.trimmed("kind").map(category).transpose()?;
    let offset = c.integer("offset");
    let limit = c.limit("limit", 1000);
    c.read(|p|{
        view(p)?;
        let bank=bank(p)?;
        let docs=p.documents();
        let modified=bank.docs().filter(|d|docs.is_unsaved(d.id)).map(|d|d.container).collect::<HashSet<_>>();
        let mut files:Vec<_>=match kind{
            Some(list)=>bank.list(list).collect(),
            None=>bank.containers().collect(),
        };
        if !filter.is_empty(){files.retain(|entry|entry.name.to_lowercase().contains(&filter))}
        files.sort_by_cached_key(|entry|entry.name.to_lowercase());
        let total=files.len();
        let files=files.into_iter().skip(offset.max(0) as usize).take(limit).map(|entry|{
            json!({"file":entry.name,"path":entry.path.relative(),"map":entry.map.as_deref().filter(|name|!name.is_empty()),"modified":modified.contains(&entry.id).then_some(true)})
        }).collect::<Vec<_>>();
        Ok(json!({"total":total,"offset":offset,"files":files}))
    })
}

pub(super) struct Target {
    pub(super) file_name: String,
    pub(super) name: String,
    file: File,
}
impl Target {
    pub(super) fn at(&self, project: ProjectId) -> ToolResult<u32> {
        if self.file.project != project {
            return Err(ToolError::new("The active project changed during model lookup."));
        }
        Ok(self.file.view)
    }
    pub(super) fn read(c: &ToolCall) -> ToolResult<Self> {
        let file = File::read(c)?;
        let name = if let Some(name) = c.trimmed("model") {
            file.models.iter().find(|s| s.eq_ignore_ascii_case(name)).ok_or_else(|| {
                ToolError::new(format!("{} has no model '{name}'. It has: {}.", file.name, file.models.join(", ")))
            })?
        } else {
            file.models.first().ok_or_else(|| ToolError::new(format!("{} holds no models.", file.name)))?
        };
        if file.models.iter().filter(|item| item.eq_ignore_ascii_case(name)).nth(1).is_some() {
            return Err(ToolError::new(format!("Model '{name}' is ambiguous within {}.", file.path)));
        }
        Ok(Self { file_name: file.name.clone(), name: name.clone(), file })
    }
    fn read_flver(&self, c: &ToolCall) -> ToolResult<Arc<Flver2>> {
        let cx = TaskContext::detached(c.host(), Some(self.file.project));
        let flver = model_core::flver_for_reading(&cx, self.file.id, &self.name).map_err(refused)?;
        c.read_at(self.file.project, |p| self.file.check(p))?;
        Ok(flver)
    }
    pub(super) fn show(&self, c: &ToolCall) -> ToolResult<DocId> {
        c.read_at(self.file.project, |p| self.file.check(p))?;
        if c.is_cancelled() {
            return Err(ToolError::new("Model load cancelled."));
        }
        let cx = TaskContext::detached(c.host(), Some(self.file.project));
        c.progress(&format!("Loading {}", self.name), None);
        let began = std::time::Instant::now();
        let check = |p: &Project| {
            if c.is_cancelled() || c.project().ok() != Some(p.id) {
                return Err(sb_contract::AppError::cancelled());
            }
            if began.elapsed() >= std::time::Duration::from_secs(120) {
                return Err(sb_contract::AppError::conflict("The model took too long to load."));
            }
            if self.file.check(p).is_err() {
                return Err(sb_contract::AppError::conflict("The active Model Editor view or file changed."));
            }
            Ok(())
        };
        let doc = model_core::show_model_while(&cx, self.file.view, self.file.id, &self.name, check)
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("A different model was selected during the load."))?;
        c.read_at(self.file.project, |p| self.check(p, doc))?;
        Ok(doc)
    }
    pub(super) fn check(&self, p: &Project, doc: DocId) -> ToolResult<()> {
        self.file.check(p)?;
        let shown = p.parts.get::<ModelViews>()?.get(self.file.view)?;
        if shown.loading().is_some() || shown.model() != Some(doc) {
            return Err(ToolError::new(format!("{} was unloaded from the Model Editor while it loaded.", self.name)));
        }
        Ok(())
    }
}

fn select_model(c: &ToolCall) -> ToolResult<Value> {
    let model = Target::read(c)?;
    model.show(c)?;
    Ok(json!({"selected":format!("{} / {}",model.file_name,model.name),"note":"Opening in the Model Editor."}))
}

fn set_model_properties(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let part = PartList::parse(c.text("part"))?;
    let index = c.integer("index");
    if c.value("values").as_object().is_none_or(|v| v.is_empty()) {
        return Err(ToolError::new("No values given."));
    }
    let model = Target::read(c)?;
    let doc = model.show(c)?;
    change_at(c, model.file.project, |p| {
        model.check(p, doc)?;
        let open = bank(p)?.open(doc)?;
        let objects = open.objects(part.kind);
        let object = *objects.get(index as usize).ok_or_else(|| part.unavailable(&model.name, objects.len()))?;
        let data = open.object(object).ok_or_else(|| ToolError::new("The model object has no properties."))?;
        let updates = fields::prepare(data, c.value("values"), "property")?;
        // The property grid can keep the other fields of a multi-object
        // edit when a parent would introduce a cycle. This tool promises a
        // single batch and must not report a refused parent as changed.
        if part.kind == ObjectKind::Node {
            for update in &updates {
                if let ([sb_fields::Step::Field(name)], Plain::I16(parent)) = (update.path.steps(), &update.new) {
                    if name == "ParentIndex"
                        && !ed_model::model_edits::remapper::can_be_under(&open.flver().nodes, index as usize, *parent)
                    {
                        return Err(ToolError::new(format!("Node {index} cannot have parent {parent}.")));
                    }
                }
            }
        }
        let (edits, changes): (Vec<_>, Vec<_>) =
            updates.into_iter().map(|u| (FieldEdit::set(object, u.path, u.new), u.change)).unzip();
        let Some(action) = EditFields::new(p, doc, edits).map_err(refused)? else {
            return Ok(json!({"changed":0,"message":"The object already has these values."}));
        };
        p.execute(model_core::history(model.file.view), Box::new(action)).map_err(refused)?;
        Ok(
            json!({"file":model.file_name,"model":model.name,"part":part.name,"index":index,"changed":changes.len(),"changes":changes}),
        )
    })
}
