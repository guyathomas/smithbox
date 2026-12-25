# Handover: the Model Editor's backend

`visual-model-core` and `visual-model-edits` (`crates/ed-model`, PRs 23 and 54) are finished and checked by a second agent. Of the
page there are the [lists](../packages/visual-model-ui-lists.md), the [properties](../packages/visual-model-ui-props.md), and the [changes and the save check](../packages/visual-model-check-diff.md). What differs from the C# on purpose is in the text of [PR 54](https://github.com/guyathomas/smithbox/pull/54).

## What the next packages have to know

- visual-model-preview-tools: `ModelDoc::display_rotation` belongs to the view in the C#, not to the model.
- visual-model-edge-grass: undo a new EDGE or GRASS file only while `Sidecar::is_new()`. After a save it is in the binder.
- visual-model-collision: `pending_files` doesn't save changed collisions yet.
- visual-model-scene: pulling to a point uses the objects' own positions. With the gizmo on the middle of the box, the C# uses what is drawn.
- Tools that use `load_for_edit` have to call `close_unused` when they changed nothing. Its comment says when a view can close the model under
  them.
- `model_core/loading.rs` (`read_then`) is the example for reading files while saves run, see [traps.md](../traps.md).

Open in `sb-edit`: a binder that is only written in part leaves the models that were written marked as unsaved; that would need a result for
each document.
