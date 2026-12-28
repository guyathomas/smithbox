use super::*;

pub(in super::super) fn view(p: &Project, editor: &'static str) -> ToolResult<HistoryId> {
    let desc = sb_core::app_host::descriptor(p)?;
    let (name, enabled) = if editor == bank::HAVOK {
        ("Havok", desc.enable_havok_editor)
    } else {
        ("Behavior", desc.enable_behavior_editor)
    };
    if !enabled {
        return Err(ToolError::new(format!("The {name} Editor is not enabled for this project.")));
    }
    if editor == bank::BEHAVIOR && uses_bhv_behaviors(desc.project_type) {
        return Err(ToolError::new("This project's behaviors use FromSoftware's .bhv format (AC6). Use list_bhv_files and the other bhv tools."));
    }
    let views =
        p.parts.get::<HavokViews>().map_err(|_| ToolError::new(format!("The {name} Editor has no open view.")))?;
    views.active(editor).map_err(|_| ToolError::new(format!("The {name} Editor has no open view.")))
}

fn dirty(p: &Project, b: &HavokBinder) -> bool {
    let docs = p.documents();
    docs.is_unsaved(b.id) || b.all_files().any(|e| b.doc(e.uid).is_some_and(|d| docs.is_unsaved(d)))
}

pub(in super::super) fn binders(c: &ToolCall, mode: Category) -> ToolResult<Vec<Value>> {
    let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
    c.read(|p| {
        view(p, mode.editor())?;
        let bank = p.parts.get::<HavokBank>().ok();
        let loc = &p.parts.get::<ProjectModel>()?.locator;
        let mut rows = mode.binders(loc).iter().filter(|e| e.name.to_lowercase().contains(&filter)).collect::<Vec<_>>();
        if mode == Category::Behavior {
            rows.sort_by_cached_key(|e| e.name.to_lowercase())
        }
        Ok(rows
            .into_iter()
            .map(|e| {
                let modified = bank.and_then(|b| b.binder(&e.path)).is_some_and(|b| dirty(p, b));
                json!({"name":e.name,"path":e.path.as_str(),"modified":modified.then_some(true)})
            })
            .collect())
    })
}

pub(in super::super) struct Binder {
    pub project: ProjectId,
    pub name: String,
    pub path: VfsPath,
    pub category: Category,
}

impl Binder {
    pub fn open(c: &ToolCall, category: Category) -> ToolResult<Self> {
        Self::named(c, category, c.text("binder"))
    }
    pub fn named(c: &ToolCall, category: Category, text: &str) -> ToolResult<Self> {
        let mut name = bank::file_name(text.trim());
        let behavior = category == Category::Behavior;
        if name.is_empty() {
            return Err(ToolError::new(if behavior {
                "A binder name is required (e.g. c0000). Use list_behavior_files to see them."
            } else {
                "A binder name is required. Use list_havok_files to see them."
            }));
        }
        if behavior {
            for suffix in [".dcx", ".behbnd"] {
                if name.to_ascii_lowercase().ends_with(suffix) {
                    name = &name[..name.len() - suffix.len()]
                }
            }
        }
        let (binder, loaded) = c.read(|p| {
            view(p, category.editor())?;
            let all = category.binders(&p.parts.get::<ProjectModel>()?.locator);
            let found = all
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(name))
                .or_else(|| all.iter().find(|f| !behavior && f.path.file_name().eq_ignore_ascii_case(name)))
                .ok_or_else(|| {
                    ToolError::new(if behavior {
                        format!("Behavior binder '{text}' not found. Use list_behavior_files to see the names.")
                    } else {
                        format!("No {category} binder '{text}'. Use list_havok_files to see them.")
                    })
                })?;
            let loaded = p.parts.get::<HavokBank>().ok().and_then(|b| b.binder(&found.path)).is_some();
            Ok((Self { project: p.id, name: found.name.to_string(), path: found.path.clone(), category }, loaded))
        })?;
        if !loaded {
            let cx = TaskContext::detached(c.host(), Some(binder.project));
            bank::open_binder(&cx, None, category, &binder.path)
                .map_err(|_| ToolError::new(format!("{} could not be read. Check the Smithbox log.", binder.name)))?;
        }
        Ok(binder)
    }
    fn get<'a>(&self, p: &'a Project) -> ToolResult<&'a HavokBinder> {
        current(p, self.project)?;
        p.parts
            .get::<HavokBank>()?
            .binder(&self.path)
            .ok_or_else(|| ToolError::new(format!("{} is no longer open. Try again.", self.name)))
    }
    pub fn files(&self, c: &ToolCall, all: bool) -> ToolResult<Vec<Value>> {
        let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
        c.read_at(self.project,|p|{
           let b=self.get(p)?;
           let mut rows=b.files(self.category).filter(|e|all||bank::is_behavior_graph(&e.name))
               .filter(|e|e.name.to_lowercase().contains(&filter)).collect::<Vec<_>>();
           rows.sort_by_cached_key(|e|e.name.to_lowercase());
           Ok(rows.into_iter().map(|e|{
              let doc=b.doc(e.uid);
              json!({"file":e.name,"loaded":doc.map(|_|true),"modified":doc.filter(|d|p.documents().is_unsaved(*d)).map(|_|true)})
           }).collect())
       })
    }
}

pub(in super::super) struct File {
    pub project: ProjectId,
    pub category: Category,
    pub binder: String,
    pub path: VfsPath,
    pub name: String,
    pub doc: DocId,
    pub uid: u32,
}

impl File {
    pub fn open(c: &ToolCall, category: Category) -> ToolResult<Self> {
        Self::named(c, category, c.text("binder"), c.text("file"))
    }
    pub fn named(c: &ToolCall, category: Category, binder: &str, given: &str) -> ToolResult<Self> {
        Self::find(c, category, binder, given, false)
    }
    pub fn find(c: &ToolCall, category: Category, binder: &str, given: &str, template: bool) -> ToolResult<Self> {
        let binder = Binder::named(c, category, binder)?;
        let project = binder.project;
        let behavior = category == Category::Behavior;
        let text = given.trim().replace('/', "\\");
        let list = if behavior { "list_behavior_graphs" } else { "list_havok_files with the binder" };
        if text.is_empty() {
            return Err(ToolError::new(if behavior {
                "A graph file is required. Use list_behavior_graphs to see them."
            } else {
                "A file is required. Use list_havok_files with the binder to see them."
            }));
        }
        let (uid, name) = c.read_at(project, |p| {
            let b = binder.get(p)?;
            let exact = b.files(category).find(|e| e.name.replace('/', "\\").eq_ignore_ascii_case(&text));
            let entry = if let Some(entry) = exact {
                entry
            } else {
                let base = bank::file_name(&text);
                let matches = b
                    .files(category)
                    .filter(|e| bank::file_name(&e.name).eq_ignore_ascii_case(base))
                    .collect::<Vec<_>>();
                match matches.as_slice() {
                    [entry] => *entry,
                    [entry, ..] if template => {
                        matches.iter().find(|e| bank::is_behavior_graph(&e.name)).copied().unwrap_or(entry)
                    }
                    [] => {
                        return Err(ToolError::new(format!(
                            "{} has no file '{given}'. Use {list} to see them.",
                            binder.name
                        )))
                    }
                    _ => {
                        return Err(ToolError::new(format!(
                            "'{given}' matches {} files; use the full path from {list}.",
                            matches.len()
                        )))
                    }
                }
            };
            Ok((entry.uid, entry.name.to_string()))
        })?;
        let cx = TaskContext::detached(c.host(), Some(project));
        let doc = bank::open_file(&cx, None, uid).map_err(|_| {
            ToolError::new(format!("{name} could not be read as a Havok file. Check the Smithbox log."))
        })?;
        Ok(Self { project, category, binder: binder.name, path: binder.path, name, doc, uid })
    }

    pub fn get<'a>(&self, p: &'a Project) -> ToolResult<&'a HavokDoc> {
        current(p, self.project)?;
        let (binder, entry) = p.parts.get::<HavokBank>()?.file(self.uid)?;
        if binder.path != self.path || binder.doc(self.uid) != Some(self.doc) || *entry.name != self.name {
            return Err(ToolError::new(
                "The file was closed, renamed or removed. Open the updated file and try again.",
            ));
        }
        Ok(p.parts.get::<HavokDocs>()?.get(self.doc)?)
    }

    pub fn select(&self, p: &mut Project, node: Option<&Place>) -> ToolResult<()> {
        self.get(p)?;
        let view = view(p, self.category.editor())?;
        editor_ui::select_loaded(p, view, self.category, self.uid, node).map_err(refused)
    }
}
