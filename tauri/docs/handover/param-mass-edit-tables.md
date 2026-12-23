# Handover: param mass edit and table groups

For an agent that knows nothing of the earlier sessions. State of 2026-12-23. Read `tauri/docs/HANDOVER.md` first.

## Done

| Package | Where | State |
|---|---|---|
| `param-mass-edit-engine`: the mass edit language | `crates/ed-param/src/mass_edit_engine/`, `tests/param_mass_edit_engine.rs` | [PR 66](https://github.com/guyathomas/smithbox/pull/66), checked by a second agent, findings fixed |
| `param-ui-tables`: groups of table params | `crates/ed-param/src/ui_tables/`, `ui/src/editors/param/ui_tables/`, `tests/ui_tables.rs`, `e2e/param-ui-tables.spec.ts` | PR 66, checked by a second agent, findings fixed |
| `param-ui-mass-edit`: the Mass Edit panel | see "The window" below | WINDOW_STATE |

`PROGRESS.md` says what is merged. What each package does differently from the C#, and why, is at the top of its `mod.rs`. Read that
before you "fix" a difference. Fixtures come from `parity-app/Generators/{ParamMassEditEngine,ParamUiTables,ParamUiMassEdit}.cs`.

