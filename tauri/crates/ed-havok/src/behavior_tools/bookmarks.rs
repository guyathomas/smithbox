//! The list of bookmarks (`HavokBehaviorBookmarksTool.cs`), and the menu item that adds or removes one.

use sb_contract::event::ViewChange;
use sb_contract::{Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{history, show};
use crate::bank::{file_name, HavokBank, BEHAVIOR};
use crate::behavior_core::{find_behavior_binder, Bookmark, Bookmarks, KeptTarget};
use crate::behavior_ui::{OfBehaviorView, Shown};
use crate::doc_model::gone;
use crate::editor_ui::{emit, HavokLinkTo, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/bookmarks", |project, args: OfBehaviorView| list(project, args.view));
    r.query("behavior/bookmark", |project, args: OfObject| {
        let bookmark = bookmark(project, args)?;
        Ok(bookmark.map(|bookmark| project.parts.get::<Bookmarks>().is_ok_and(|bookmarks| bookmarks.has(&bookmark))))
    });
    r.edit("behavior/bookmark/show", |project, args: OfBookmark| {
        let OfBookmark { view, bookmark } = args;
        let binder = find_behavior_binder(project, &bookmark.binder)?.path.clone();
        let file = HavokLinkTo::Name { name: file_name(&bookmark.file).to_owned() };
        show::go(project, view, &binder, file, Some(KeptTarget::Object { locator: bookmark.object, open: None }))
    });
    r.task("behavior/bookmark/toggle", |cx, args: OfObject| {
        let bookmark = cx.read(|project| bookmark(project, args)?.ok_or_else(gone))?;
        Bookmarks::toggle(&cx, bookmark)?;
        announce(&cx)
    });
    r.task("behavior/bookmark/remove", |cx, args: OfBookmark| {
        Bookmarks::remove(&cx, &args.bookmark)?;
        announce(&cx)
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfBehaviorToolObject")]
struct OfObject {
    view: u32,
    object: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfBehaviorBookmark")]
struct OfBookmark {
    view: u32,
    bookmark: Bookmark,
}

/// The bookmarks in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BookmarkedBehavior {
    /// `c0000/c0000.hkx`.
    label: String,
    bookmarks: Vec<Bookmark>,
}

/// `None` for what no bookmark can lead to, such as an event.
fn bookmark(project: &Project, args: OfObject) -> Result<Option<Bookmark>> {
    let shown = Shown::need(project, args.view)?;
    let (binder, file) = project.parts.get::<HavokBank>()?.file(shown.file)?;
    let place = shown.place(args.object);
    Ok(place.and_then(|place| Bookmark::new(&shown.behavior(), &binder.name, &file.name, &place)))
}

/// Those of the file that is shown come first, then the others by their files.
fn list(project: &Project, view: u32) -> Result<Vec<BookmarkedBehavior>> {
    let key = |binder: &str, file: &str| (binder.to_uppercase(), file.to_uppercase());
    let shown = match Shown::of(project, view)? {
        Some(shown) => {
            let (binder, file) = project.parts.get::<HavokBank>()?.file(shown.file)?;
            Some(key(&binder.name, &file.name))
        }
        None => None,
    };
    let bookmarks = project.parts.get::<Bookmarks>().map(Bookmarks::list).unwrap_or_default();
    let mut sorted: Vec<_> = bookmarks.iter().map(|one| (key(&one.binder, &one.file), one)).collect();
    sorted.sort_by_key(|(key, _)| (Some(key) != shown.as_ref(), key.clone()));
    let files = sorted.chunk_by(|(a, _), (b, _)| a == b).map(|file| BookmarkedBehavior {
        label: file[0].1.file_label(),
        bookmarks: file.iter().map(|(_, bookmark)| (*bookmark).clone()).collect(),
    });
    Ok(files.collect())
}

/// All views list them.
fn announce(cx: &TaskContext) -> Result<()> {
    cx.uncancellable().edit(|project| {
        for (view, _) in project.parts.get::<HavokViews>()?.open_views(BEHAVIOR) {
            emit(project, history(view), ViewChange::Filter);
        }
        Ok(())
    })
}
