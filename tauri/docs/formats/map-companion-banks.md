# Companion files of a map

The `map-companion-banks` package registers Map Editor banks under `ed_map::companion`. A map load discovers these files through the project file system. The banks keep their original compression and container metadata. Loading and writing are worker operations. Undo and redo replace the live data of a document and carry its original bytes through the save.

| Files | Where to edit |
| --- | --- |
| AIP, MPW, MSLD, BTAB, BTPB, FVB and ACB | Ordinary Map Editor entities. The archive code reopens shared binders to preserve entries written by other maps or banks. FVB version 1 refuses a colour texture change that it cannot store. |
| NVM, MCP and MCG | `legacy::Snapshot` provides the NVM map with current part placements. It handles the Demon's Souls loose files as well as the binder and retains unrelated entries. |
| NGP | The same snapshot provides the DS2 mesh list and maps its indices to live MSB navmesh parts. |
| NVA, HKX and NVC | `navigation::Snapshot` joins the live files before a tool runs. Its replacement groups all changed documents in one undo step. An NVC belongs to both tiles. Save All writes it once and closing one tile leaves the other one editable. |
| MFR | `mfr` reassigns regions to their cells on save. |
| EDGE and Wall | `sekiro` handles object and collision edges, walls and no-jump marks. Remap the marks when changing the corresponding collision shape keys. |
| AEP | `prefab::members` resolves the members of a Duskbloods prefab for collision and rendering. |

## Editing

Capture a snapshot while holding the project lock. Work on the clone outside the lock. Replace it only if the snapshot still matches the live project. The two navigation banks offer independent vanilla reads for validation. They leave the data in the editor unchanged.

An absent optional file can be created after the bank has scanned that map successfully. A file that failed to parse cannot be replaced as if it were absent. Existing documents remain separate from the edits of sibling files in the same binder. This matters for the ER open-world AIP binder and the DS2 split GI archive.

## Checks

Run `cargo test --locked -p ed-map --test companion` and `cargo test --locked -p sb-navmesh --test nav_nvm`. The tests use synthetic maps with real container formats. They cover opening, field edits, linked undo, redo, save and reopen, rejected writes on malformed data, restoration of exact packed bytes, shared connection ownership, stale placements and compression preservation. Retail saves and frame-by-frame behaviour in the games still need verification.
