# Handover: code editor and timeline

`ui/src/lib/code-editor` (script editor and long text field) and `ui/src/lib/timeline`, with `sb_contract::timeline` for the Rust side, are
finished: compared with the C#, attacked by a second agent, and the fixes checked again (PR 43). No second agent looked at the types in
`sb-contract`. [architecture/code-editor.md](../architecture/code-editor.md) and [architecture/timeline.md](../architecture/timeline.md) say
how to use both and end with what is known and left. `code-editor.html` and `timeline.html` in `ui` show them with made-up data (`pnpm dev`).

## Next step

No editor uses them yet. The first are script-lua-editor, script-emevd-code-tools, script-esd-code and script-text-ui for the code editor;
script-tae-ui-timeline, the Animation Editor and script-cutscene-ui for the timeline.

- **The first script editor** has to write the Rust side of an edit: accept a text when `version` is the document's, or when `follows` is true
  and the document's last change came from this same editor; refuse it otherwise. Rust has to remember who made the last change. Lines and
  columns count from 0, columns in UTF-16 units and not bytes.
- **The first timeline** has to keep the rules at `Drag` and `Picked` in `sb-contract`, above all: change nothing when `drag.id` is there
  but not selected.

## Traps

- Don't open the kit's `Popup` from inside the editor: closing it applies half-typed text.
- Change `session.svelte.ts`, `undo.ts` or `asked.svelte.ts` only with the random tests beside them.

Never tried: WebView2, WebKit, input methods, a graphics card, real scripts and animations.
