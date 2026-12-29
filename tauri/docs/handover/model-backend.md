# Handover: the Model Editor's backend

`visual-model-core` and `visual-model-edits` (`crates/ed-model`, PRs 23 and 54) are finished and checked by a second agent. Of the
page there are the [lists](../packages/visual-model-ui-lists.md), the [properties](../packages/visual-model-ui-props.md), and the [changes and the save check](../packages/visual-model-check-diff.md). What differs from the C# on purpose is in the text of [PR 54](https://github.com/guyathomas/smithbox/pull/54).

## What the next packages have to know

- visual-model-preview-tools: `ModelDoc::display_rotation` belongs to the view in the C#, not to the model.
- visual-model-edge-grass: undo a new EDGE or GRASS file only while `Sidecar::is_new()`. After a save it is in the binder.
- `pending_files` includes changed collision layers. Saving a layer alone preserves the current FLVER bytes.
  An undo can remove a new layer before its first save. After publication its binder entry remains.
- visual-model-scene: pulling to a point uses the objects' own positions. With the gizmo on the middle of the box, the C# uses what is drawn.
- Tools that use `load_for_edit` have to call `close_unused` when they changed nothing. Its comment says when a view can close the model under
  them.
- `model_core/loading.rs` (`read_then`) is the example for reading files while saves run, see [traps.md](../traps.md).

## Partial saves

`PendingFile::group` records each document whose entire share of a write succeeded. If another file fails,
`on_saved_documents` updates the completed models. Each model must finish all its writes before its unsaved
mark clears. Changed missing sidecars produce an error and remain unsaved. A missing untouched sidecar produces a warning.

`read_then` waits for the save to finish and retries if the container's save generation changed during a read.
The grouped write and reload cases are covered by the `saving` and `model_core` tests.
