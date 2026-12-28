# FX merge

The FX Editor compares the live project with the game and an incoming project, mod folder, SFX binder, loose effect or folder of loose effects. Its File menu can start a review from a picked file. The comparison matches versions by effect ID and shared binders, including compressed and uncompressed variants. Signatures ignore FXR3 layout differences. Older effects use the editor's own reader and writer.

- A review shows changed effects, conflicting versions, references and resource changes. Bringing in a conflict on a free ID keeps both effects and retargets incoming proxies. A new loose effect needs a destination binder. An omitted binder in a mod folder leaves its effects intact.
- Applying first checks the live documents and binder memberships. Effect, proxy and resource list edits share one undo step. New binder files are created without overwriting an existing file and indexed without closing the other open effects.
- The C# editor skips individual stale effects. If a chosen move to a new ID fails its checks, the Rust editor stops the merge before applying edits. Otherwise an incoming proxy could call the local effect at the original ID. Stale edits without a move are still skipped individually.
- Bringing textures and models is optional. As in the Resources tool, imports remain pending across undo until they are saved or removed. The source bytes are checked again before staging. If two selected binders need different bytes for the same staged resource name, save and merge the imports separately.
- Save checks each pending resource against its destination when the binder was indexed or the resource was last saved. A new, missing, moved, edited or ambiguous member stops that binder's save and leaves the import pending. Unrelated members retain their latest contents.
- Full Mod Merge can combine individual effects, embedded resources and ASCII CRLF resource lists. The caller controls conflict choices.

The Rust fixtures in `crates/ed-fx/tests/merge.rs` exercise version selection, removal, renumbering, proxy links, old formats, stale input, loose effects, resource staging and undo, binder additions and whole-mod merging. The Svelte test in `ui/src/editors/fx/merge` covers review controls and application. The merge received independent source review. Live game data and the C# application have not been exercised here.
