# Script editor and long text: `lib/code-editor`

For the packages that show a script or a long text. The rest of the page is in [ui.md](ui.md).

Two components over CodeMirror 6. `CodeEditor` shows a script that Rust owns: Lua and Havok scripts, event scripts, talk scripts. `CodeTextBox`
is a field for longer text, such as game text, CSV and reports; short text without colours can stay with the kit's `TextArea`. They behave as the
C# `CodeEditorWidget` and `CodeTextInput`, with the same keys, find bar, folding, completion and descriptions. `code-editor.html` shows
all of it with made-up data.

```svelte
<script lang="ts">
  import { CodeEditor, CodeTextBox, html, lua } from '$lib/code-editor'
  let editor = $state<ReturnType<typeof CodeEditor<number>>>()
</script>

<CodeEditor
  bind:this={editor}
  doc={{ key: `script/${script.id}`, text: script.text, version: script.version, target: script.id }}
  language={lua}
  label={t('LUA_Script')}
  readonly={!editing}
  markers={{ version: problems.version, items: problems.items }}
  complete={({ separator, receiver }) => names(separator, receiver)}
  hover={(word) => api.call('lua/describe', { name: word.text })}
  oncommit={({ text, target, version, follows }) => api.call('lua/set-text', { script: target, text, version, follows })}
/>

<CodeTextBox value={entry.text} target={entry.id} label={t('TEXT_Contents')} language={html} wrap rows={{ min: 3 }}
  oncommit={(text, target) => api.call('text/set', { entry: target, text })} />
```

**When typing is applied.** When the keyboard goes elsewhere on the page, the editor is hidden, another `key` is shown, `readonly` is turned on or
the component is taken down. In a script Escape applies too; in a text box it puts the old text back. The find bar, the lists and the menu are
part of the editor, and the program's window losing the keyboard is not leaving. `finishEdits()` applies and keeps the keyboard, so `Save`
needs nothing more. `flushCodeEditors()` does it for scripts only and gives the answers.

Text that Rust refuses or hasn't got yet is in `pendingCodeEdits()`. List it as drafts, so that the question before closing knows of it:

```ts
defineDrafts(() =>
  pendingCodeEdits()
    .filter(({ key }) => key.startsWith('script/'))
    .map(({ key }) => ({ guid, project, name: t('LUA_Editor'), files: [fileOf(key)], save: () => apply(key) })),
)
async function apply(key: string) {
  const refused = (await flushCodeEditors((one) => one === key)).find((result) => result.state === 'refused')
  if (refused) throw new Error(refused.message)
}
```

- **Call the API in `oncommit` before the first `await`.** Then a save that follows comes after the edit. Use the `target` it gets, not the selected
  one: it is the one from when typing began. The same goes for the box's `oninput`.
- **`version` and `follows` say what the text was typed over.** Rust accepts the edit when `version` is the document's. With `follows` it was also
  typed over an earlier edit of this editor that has no answer yet, so Rust accepts it too when that edit was the document's last change. Else
  somebody else has changed the document, and Rust refuses.
- **Keep `oncommit` as long as something can be typed.** To forbid editing for a while turn on `readonly`, which applies what was typed.
- **Return a refusal, don't throw it, when there is a place to show**: `{ state: 'refused', message, at }`. A promise that fails counts as a refusal
  without a place. The text stays with its marker and is tried again whenever the editor is left and with the next save. A text box
  tries unchanged text again only with a save. Only a change by somebody else takes its place, not an earlier edit that Rust has written anew.
- **A new `doc` can wait.** It isn't shown while an edit is on its way, or while the keyboard is in an editor that isn't read-only. The same text
  with a new version keeps everything, also the undo of what was typed. Another text keeps caret, folds and place, but undo starts again. Another
  `key` is shown at once and from the top. `doc` and `markers` can be new objects or be changed in place.
- **`ondiscard` is the only place where lost text can be saved.** It gets text that was never applied when another text takes its place or the
  editor is closed. Without it the user is only told, by the window's error handler. A text box has no `ondiscard` and does the same.
- `status.pending` stays true for refused text. Undo of the document should call `flush()` first: Ctrl+Z in the editor only undoes typing.
- Markers and refusals count lines and columns from 0, columns in UTF-16 units. Rust counts bytes, so it has to convert.
- In `oncaretline`, don't select anything for `link`, `goto` and `text`, or a followed link jumps back. For a jump that only follows a selection use
  `goTo(line, { unlessFocused: true })`. To select a document and go to a line of it, use `goTo(line, { key })`, which waits for that document.

**What the host gives.** `complete` is asked once for a word, when the list opens, and must not filter by the letters typed so far. It may be slow: the
words of the text are there at once and the rest joins them. `link.test` runs with every move of the mouse while Ctrl is held, so it needs its
names in the page.
`hover` gets names, numbers and whole strings, never comments, and returns null for what it doesn't know.

**A language** is an object with a function over lines: `tokenize(line, state, emit)` returns the state the next line starts with, and nothing but
these two may change its answer. Colours, brackets, folds, links and completion all read its tokens. `lua` and `html` are here; the event
and talk scripts bring their own (`tests/languages.ts` has both in short). Without `folds` a text folds by indentation.

**The text box** needs either `oninput` (the page keeps every key, as in a dialog) or `oncommit`. A failed promise shows its message under the box. With
`rows` it grows with its text, else it fills its parent, which then needs a height. While the keyboard is in it, a new `value` waits; another
`target` or `key` is shown at once. A line with any Arabic goes from right to left; tags in it keep their direction.

Tab width, spaces, visible white space, completion and descriptions come from the program's settings, not from props.

**What it doesn't do:** format or indent by the language, close brackets by itself, search in other files, show line changes, or keep undo, folds
and place for a script while another is shown in the same editor. The expression search uses JavaScript's rules, not .NET's: `\d`, `\w` and `\b` know only
ASCII, and `(?i)` or `(?>...)` show as invalid. An expression that takes longer than a second is given up. Text drawn in Chromium: 300 KB of Lua
takes about 10 ms for a key, and a read-only text of 5 MB opens in 20 ms.

**Known and left**

- Rust's side of `version` and `follows` isn't written yet: the first script editor has to remember who made the last change of a document.
- A `CodeTextBox` with `oncommit` shows an older value for a moment when that value arrives after two more edits were sent.
- `discard()` while an edit is on its way: the next edit can be refused as a conflict, or replace that edit.
- An editor that is moved to another place of the page scrolls to its start. The dock doesn't move panels that way.
- A `CodeTextBox` that is the first field of a kit `Dialog` doesn't get the keyboard, because the dialog looks for an `input` or `textarea`.
- What opens over the editor must not be the kit's `Popup`: closing one runs `finishEdits()`, which would send half-typed text.
- Never tried: WebView2, WebKit, input methods such as Japanese, screen readers, real game scripts.
- Nothing imports the package `codemirror` any more. It can go from `package.json`.

`tests/random.test.ts` types at random and looks for lost text. Change `session.svelte.ts` or `undo.ts` only with it. Clipboard tests belong in
`clipboard.test.ts`, as test files run side by side and share one clipboard.
