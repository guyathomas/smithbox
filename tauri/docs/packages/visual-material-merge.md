# Material merge

In the Material Editor, choose Data Transfer → Merge or open Merge in Tools. It compares materials from another project, a loose material, a binder, or JSON exported from Smithbox. The implementation in `ed-material/src/merge` follows `MaterialMerge.cs`, `MaterialMergeSource.cs` and `MatMergeTool.cs`.

- Exact binder and entry paths take precedence over the material's short name. Duplicate entries follow binder load order. Unreadable entries produce a notice. Only a complete binder from the source project's own folder can imply deletions.
- For changes on both sides, compare the header and match parameters, samplers and textures by name. Repeated names and incompatible shader changes require a whole-material choice. Added entries follow the preceding source entry. MATBIN keys follow newly taken names and paths.
- Choose a binder for new materials. An incoming name already used elsewhere has a separate option to add a numbered copy. The panel checks the proposed result. Apply skips invalid results and stale entries, then groups replacements, insertions and deletions in a single undo step. Saving remains separate.
- The full-mod tool has different rules for MATBIN conflicts. It is tracked in `param-merge-full-mod`.

## Verification

Run `cargo test -p ed-material --test merge` for synthetic DS3 and ER material projects, binder and export sources, modified documents, undo and redo. In `ui`, run `pnpm exec vitest run src/editors/material/merge src/editors/gparam/merge src/editors/text/tools/merge.test.ts` for the shared review controls. Live comparison against the C# tool is still pending.
