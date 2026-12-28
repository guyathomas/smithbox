//! Selective undo of a text inside a binder with several scripts.
use super::*;

struct Text {
    doc: DocId,
    index: usize,
    id: u32,
    value: i32,
    refuses: bool,
}

impl Action for Text {
    fn independent_object(&self) -> Option<u32> {
        Some(self.id)
    }
    fn apply(&mut self, p: &mut Project, _: bool) -> Result<Changes> {
        let value = &mut data(p).docs.get_mut(&self.doc).unwrap()[self.index].1;
        std::mem::swap(&mut self.value, value);
        Ok(Changes { docs: vec![self.doc], ..Default::default() })
    }
    fn undo(&mut self, p: &mut Project) -> Result<Changes> {
        if self.refuses {
            return Err(AppError::refused("busy"));
        }
        self.apply(p, false)
    }
    fn describe(&self) -> Description {
        Description::new(format!("script {}", self.id))
    }
}

fn text(p: &mut Project, doc: DocId, index: usize, value: i32, refuses: bool) -> Result<u32> {
    let id = data(p).docs[&doc][index].0;
    p.execute(MAIN, Box::new(Text { doc, index, id, value, refuses }))?;
    Ok(id)
}

#[test]
fn same_document_steps_keep_a_path_back_to_the_saved_state() {
    let w = World::new();
    let a = w.open("a", &[1, 2, 3]);
    let b = w.open("b", &[4]);
    let put = |doc, i, v| w.edit(|p| text(p, doc, i, v, false));
    put(a, 0, 10);
    w.save();
    let first = put(a, 0, 11);
    let second = put(a, 1, 20);
    put(b, 0, 40);
    put(a, 2, 30);
    w.edit(|p| p.undo_independent(MAIN, first)).unwrap();
    assert_eq!(w.read(|p| values(p, a)), [10, 20, 30]);
    assert!(w.is_unsaved(a));
    w.edit(|p| p.undo_independent(MAIN, second)).unwrap();
    assert_eq!(w.read(|p| values(p, a)), [10, 2, 30]);
    w.edit(|p| p.undo(MAIN)).unwrap();
    assert!(!w.is_unsaved(a));
    assert!(w.is_unsaved(b));
    w.edit(|p| p.undo(MAIN)).unwrap();
    assert!(!w.is_unsaved(b));
    for _ in 0..4 {
        w.edit(|p| p.redo(MAIN)).unwrap();
    }
    assert_eq!(w.read(|p| values(p, a)), [11, 20, 30]);
    assert_eq!(w.read(|p| values(p, b)), [40]);
    w.save();
    assert_eq!(w.text("a.txt").as_deref(), Some("[11, 20, 30]"));
    assert!(!w.is_unsaved(a));
    w.edit(|p| p.undo_independent(MAIN, second)).unwrap();
    assert!(w.is_unsaved(a));
    put(b, 0, 41);
    assert!(w.edit(|p| p.redo(MAIN)).is_none());
    w.save();
    assert_eq!(w.text("a.txt").as_deref(), Some("[11, 2, 30]"));
}

#[test]
fn a_group_or_structural_edit_blocks_the_search_even_with_one_child() {
    let w = World::new();
    let a = w.open("a", &[1, 2]);
    let id = w.edit(|p| text(p, a, 0, 10, false));
    w.edit(|p| p.group(MAIN, Description::new("group"), |p| text(p, a, 1, 20, false)));
    assert!(w.edit(|p| p.undo_independent(MAIN, id)).is_none());
    assert_eq!(w.read(|p| values(p, a)), [10, 20]);
    w.edit(|p| p.undo(MAIN)).unwrap();
    edit(&w, a, 14);
    assert!(w.edit(|p| p.undo_independent(MAIN, id)).is_none());
    assert_eq!(w.read(|p| values(p, a)), [14, 2]);
    w.edit(|p| p.undo(MAIN)).unwrap();
    w.edit(|p| p.undo_independent(MAIN, id)).unwrap();
    assert!(!w.is_unsaved(a));
}

#[test]
fn refused_undo_preserves_the_order_and_the_document_mark() {
    let w = World::new();
    let a = w.open("a", &[1, 2]);
    let id = w.edit(|p| text(p, a, 0, 10, true));
    w.edit(|p| text(p, a, 1, 20, false));
    w.save();
    let before = w.read(|p| names(p, MAIN));
    w.edit(|p| {
        assert_eq!(p.undo_independent(MAIN, id).unwrap_err().code, ErrorCode::Refused);
        Ok(())
    });
    assert_eq!(w.read(|p| names(p, MAIN)), before);
    assert!(!w.is_unsaved(a));
    w.edit(|p| p.undo(MAIN)).unwrap();
    assert_eq!(w.read(|p| values(p, a)), [10, 2]);
    assert!(w.is_unsaved(a));
}
