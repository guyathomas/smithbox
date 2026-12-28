# Behavior merge

Save the open behavior, then select the incoming behavior in the Merge tool. The game copy supplies the common base by default. You can also pick another base file. When a binder contains multiple behaviors, select the entry to compare in each source.

The review compares the three graphs using names, classes and occurrences within the same collection. If several states in one machine share a name, references and transitions distinguish them by their order in that machine. The review separates state membership, state ordering, lists, named variables and events, references and individual fields. Select a conflict strategy, override the choice for a whole object or a single change, and opt in to removals. The virtual list and summary draw on the same plan.

Applying the review edits the selected document in one history step. Added names are installed before dependent objects. State IDs are reserved before import, and references follow the remapped IDs. A variable changing between scalar, vector or pointer storage brings its initial value and storage index together. The importer reports changes it cannot map, and aborts if a reserved state cannot be installed safely. Changing the selected file, an active document revision or a choice invalidates outdated apply requests.

The fixtures in `crates/ed-havok/tests/behavior_merge.rs` cover external bases and binder entries, choice priority, stale plans, additions and removals, state ordering and restoration, reference rewrites, ID collisions, variable storage and undo. The UI test is in `ui/src/editors/behavior/merge`. The merge received independent source review. A side-by-side comparison of game files in both applications remains unverified.
