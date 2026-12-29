# Character Scale

Open a character CHRBND in the Model Editor and select Character Scale from its context menu. Bloodborne, Dark Souls III, Sekiro, Elden Ring, Nightreign and Armored Core VI are supported.

Choose an in-place edit or make a copy. A blank destination selects the next free character number. Review the file list, borrowed rigs, shared references and proposed param changes before applying. Save model edits first. Before scaling animations in place, close that animation set in the Animation Editor, including any character borrowing the same clips. The tool checks the active character, file contents and param revisions again before publication.

- Model, skeleton, animation, ragdoll, cloth, behavior and time act changes are selectable. The mass option also scales physical quantities according to their units. The result reports any clips the animation codec could not scale.
- File edits go to the project immediately. Copies reserve new paths and refuse to replace an existing file. Editing in place refreshes the open model, including its animation cache.
- Changes to loaded params use one Param Editor undo step. Save those edits in the Param Editor. Undoing the row changes leaves the character files in place.

`parity-app/Generators/VisualCharacterScale.cs` uses the linked C# implementation to generate fixtures in `crates/ed-model/tests/fixtures/character-scale`. Rust tests compare model, animation, Havok, time act, sound and param data and exercise the registered commands on synthetic projects. Browser tests cover the preview and apply flow. The file and param stages and UI received independent review. Verification in a running game requires separate game installations.
