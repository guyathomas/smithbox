use sb_contract::{Availability, Descriptor, Editor, Project, Result, TaskContext};
use sb_project::project_model;

use crate::actions::Bookmarks;
use crate::search::Searches;
use crate::tree::{update, FileTree};
use crate::unpack::Unpacking;
use crate::views::{navigate, FileViews};
use crate::EDITOR;

/// The File Browser (`FileBrowserScreen.cs`). It changes no file, so there is nothing to save or undo.
pub struct FileEditor;

impl Editor for FileEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        let bookmarks = Bookmarks::load(cx)?;
        cx.edit(|project| {
            project.parts.insert(bookmarks);
            project.parts.get_or_default::<FileViews>();
            project.parts.get_or_default::<Searches>();
            project.parts.get_or_default::<Unpacking>();
            Ok(())
        })?;
        update(cx, false)?;
        cx.progress(1, 1)
    }

    fn unload(&self, project: &mut Project) {
        project.parts.remove::<FileTree>();
        project.parts.remove::<Bookmarks>();
        project.parts.remove::<FileViews>();
        project.parts.remove::<Searches>();
        project.parts.remove::<Unpacking>();
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }
}
