# script-cutscene-core

`ed-cutscene/src/core`: the cutscenes of a project (`.cutscenebnd` and `.remobnd`), what is in them, and everything that changes them.
It registers the `Editor` for `cutscene` and has no commands: those come with script-cutscene-ui. Specification: map-script §8.

## What it exports

```rust
// bank: the cutscenes of the project
bank::load(&TaskContext); unload(&mut Project)             // the list; `CutsceneEditor` calls them
bank::open(&TaskContext, DocId)                            // reads one, which stays open
CutsceneBank                                               // a Part: cutscenes(), cutscene(doc), find(name), content(doc), meta
    name_refusal(beside, name, is_file), rename_refusal, suggest_name, delete_refusal       // the keys of texts
bank::edit(project, view, doc, name, |content, new_id| ..) // one step of the view's history. None: nothing changed
bank::snapshot(project, doc) + commit(.., before, after)   // the same for what takes long, such as change_length
bank::{add_blank, add_starter, paste, rename, delete}(&TaskContext, view, ..)
bank::index(&TaskContext) -> Index { templates, starters } // of all cutscenes, for new events and cuts
bank::animation_reader(&Project)                           // for the functions below that take a reader

// Content: a cutscene without anything of the program. Cheap to copy, and everything has an id
Content { header, resources, cuts, havok, cameras }: resource(id), cut(id), cut_of(event), havok_of(animation), .._mut(id)
Cut { timelines { events } }; Link::{To(id), Index(i)}     // for parents and resources; an index is one that the file has wrong

events::{add_event, duplicate_event, delete_event, add_offsets, set_duration, unplaced_animations}
cuts::{add_cut, rename_cut, delete_cut, copy_cut -> CutClip, paste_cut, name_refusal, suggest_name, delete_refusal}
starter::{describe, strip}                                 // a cut with only the player and a camera
length::{set_length, change_length}(.., LengthMode::{Hold, Loop, Stretch}) -> LengthPreview, LengthReport
actors::{NewActor, add_to_havok, move_in_havok, change_havok, ActorTemplate, add_actor, remove_actor, set_equip_disp_type}
placement::{placements, root_of, shift, player, root_world, stand, move_cut}
camera::{CameraKeys, BaseCamera, Axes, CameraClip, import, bake, file_fov, vertical_fov}
meta::Meta::find(parameter); cast::{read_maps, find}       // names of parameters; the enemy of a map that an actor is
```

Documents are `DocKey::new("cutscene", path)`, histories `HistoryId { editor: "cutscene", view }`. Ids are of the project. A step
keeps the content before and after it, which share all that didn't change. An undo puts back only what its step changed, so two
views can edit one cutscene; when both changed the same thing, the undo is refused with `Conflict`.

To add an actor: `NewActor` from the character's skeleton and clip, `place_at` for where it stands, `change_havok` with
`add_to_havok`, then `add_actor`, all on one `snapshot`.

Camera keys are a file of the project (`keys_path`). A save makes the clips from them, and always from the game's own clip, so that
saving twice doesn't move a camera twice. `HavokFile::working` never has them; `base` is what they apply to. The page has to draw a
camera with keys with `CameraKeys::evaluate`.

## What differs from C#

- An edit that changes nothing is no step.
- A save replaces only the Havok files in the binder whose content is another one. C# writes all it has touched.
- Camera clips can differ from C#'s in the last bits, as can the angles of an imported camera clip: sines and angles come from
  another library. Everything else in a saved file is the same to the byte.
- A new Havok file whose name isn't `a` and a number gets the next free id in the binder. C# goes through the files in the order of a
  dictionary there, so two such files can get each other's ids.
- A renamed cutscene is another document. If the game has one under the old name, that one is in the list again, as in C#. The
  rename can't be undone while an edit of another view since then would get lost.
- A cutscene whose file is about to be replaced by the game's can't be edited or renamed until the save.
- A keys file that can't be read stays as it is while no camera has keys; C# replaces it by an empty one. When a cutscene is
  deleted, its keys go to the backup folder with it.
- An imported camera clip in a cut with a scale of 0 is placed as in the world; C# writes keys that aren't numbers.

## Left to others

- script-cutscene-ui: the page, its commands, `navigate`, and subtitles with their voices (`CutsceneTalk`, which needs the texts).
- script-cutscene-viewport: actors, playing, sounds, fades, effects, the map behind the cut, and the handles.

## Tests

`tests/cutscene_core.rs` plays 20 rows of 14 random edits in made-up cutscenes of five games. After each edit the MQB, the Havok
files and the camera keys are compared with C#, and at the end the saved file. No real cutscene was read yet: that is W32 in
[PROGRESS](../PROGRESS.md).
