# script-tae-data

`ed-tae/src/tae_data`: the time acts of a project and its game: finding, reading, comparing with the game's, saving. It registers the
`Editor` for `tae` and the task `tae/scan`, which runs by itself when the project is loaded. Specification: map-script §1, §5, §11 and
map-script-2 §12, §13.

## Words

- A **source** is a binder with time acts: the anibnd of a character, the binder of an object or asset, or a behbnd of Armored Core VI
  (`SourceKind`, `SourceRules`). It is a document once a view has opened it. An **entry** is one time act in it (`a000`).
- **uid** is the id that the project gives to a source, entry, animation, event or event group. It is not the game's ID, and stays when
  that one changes. New ones come from `with_ids(&project, count, |ids| ..)`.
- A **full ID** is that of an animation with the category of its time act: 3000 in `a005` is 5003000 (the digits depend on the game:
  `entry.full_id`, `rules.animation_name`).

## What it exports

```rust
pub struct TimeActBanks;                             // a Part. all_sources, model_sources, source(uid), source_at(&path)
banks.find_entry(uid); find_animation(uid); find_event(uid) -> with everything around it; find(uid) -> Option<Place>; doc_of(uid)
banks.animation(uid)                                 // also one that was taken out
banks.edit_event(uid, |event| ..); edit_animation; edit_time_act; hold_*; take_*; place_*; set_pending      // only actions call these
open_source(&TaskContext, source); release_source(&mut Project, source)      // read when a view needs it, closed when none does
add_character_source(&TaskContext, &path)            // a character that has an anibnd but wasn't listed
source.entries(); .entry_status; .animation_status; .animation_diff; .vanilla_animation; .free_category; .check_name; .pending()
TimeActAssets: def(source_name) -> TimeActDef { event, parameters, field, annotation, display_name, simulation, alias_parameter }
AnimationFilesOf::new(source).open(..) -> AnimationFiles     // the .hkx or .hkt files beside the time acts: read, home_of, import_binders
MovedFiles::retarget, prepare_files                  // the files that a copied time act needs
CopiedAnimation; importers; identical_events; match_events; preview_forced; why_no_layout; registration, why_not_register
check_before_save; save_issues(&Project, SaveScope); pending_files(&Project, SaveScope)
```

Reading needs only the shared lock. Whoever changes something does so in an action and names the source's document in the `Changes`.

## What differs from C#

- Undoing the delete of a time act after a save, when another one took its ID, loses the time act in C#. Here it comes back.
- The padding behind an event's parameters is kept. C# takes it off when the animation is shown, so its saved bytes depend on what was looked at.
- Event groups of Armored Core VI that hold only raw data count when groups are compared.
- Copied animations keep missing group data of Demon's Souls, and an end time that is really 100.

## Left to the others

- **core-shell-ui:** before a save, C# asks whether to fix the problems, save anyway or cancel. Save All and closing have no place for the
  question, so `save` goes ahead and reports them as warnings. `tae/save-check` and `tae/save-check/fix` are there for the question.
- **script-tae-playback:** the models in the binder at `TimeActSource::model` (`PopulateModelList`, `GetPrimaryModel`).

Tests: `tests/tae_data.rs`, with projects made by `parity-app/Generators/ScriptTaeData.cs` for ten games. No real game file was read yet.
