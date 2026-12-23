/** What the code editor and its hosts say to each other. */
import type { MenuItem } from '$lib/kit'

/** From 0. `column` counts UTF-16 units, as C# and JavaScript do; Rust has to convert its own columns. */
export interface Pos {
  line: number
  column: number
}

/** The text as it is typed. Reading a line is cheap, `toString()` is not. */
export interface TextView {
  readonly lineCount: number
  /** Without its line break. */
  line(index: number): string
  /** With `\n` between the lines. */
  toString(): string
}

export type TokenKind =
  'default' | 'keyword' | 'builtin' | 'function' | 'constant' | 'number' | 'string' | 'comment' | 'operator'

/** A coloured part of a line. What no token covers is `default`. */
export interface Token {
  start: number
  end: number
  kind: TokenKind
}

export type EmitToken = (start: number, end: number, kind: TokenKind) => void

/** A language is a function over lines. Colours, brackets, folds, links, hover and completion all read its tokens. */
export interface Language {
  name: string
  /** Put before a line by Ctrl+/. Left out: that key does nothing. */
  lineComment?: string
  /**
   * Gives the tokens of a line in order and returns the state the next line starts with; the first line starts with 0. The
   * answer may depend on nothing else, because it is kept.
   */
  tokenize(line: string, state: number, emit: EmitToken): number
  /**
   * The lines that start a fold, each with the last line it hides. Null: the text doesn't balance right now. Left out: by
   * indentation.
   */
  folds?(doc: TextView, tokens: (line: number) => readonly Token[]): ReadonlyMap<number, number> | null
  /** Offered everywhere but after `.` and `:` and in strings and comments. */
  completions?: readonly CompletionItem[]
}

/** What is under the mouse: a name or a run of symbols, or a whole string or number. */
export interface Word {
  from: Pos
  to: Pos
  text: string
  kind: TokenKind
  /** It begins with a letter, a digit or `_`. */
  isWord: boolean
  /** For what stands around it. */
  doc: TextView
}

export interface CodeMarker {
  line: number
  /** Without `endColumn`, or with the same: the word at this column. */
  column: number
  endColumn?: number
  severity: 'error' | 'warning'
  message: string
}

/** They also order what matches equally well, in this order. */
export type CompletionKind = 'method' | 'function' | 'constant' | 'variable' | 'keyword' | 'builtin' | 'word'

export interface CompletionItem {
  label: string
  kind: CompletionKind
  /** Shown under the list for the selected item. May have several lines. */
  detail?: string
  /** Typed instead of the label. */
  insert?: string
}

export interface CompletionContext {
  doc: TextView
  caret: Pos
  /** The part of the word before the caret when it was asked; the answer must not be filtered by it. */
  prefix: string
  /** The columns where the whole word starts and ends. */
  start: number
  end: number
  /** What stands before the word, and the name before that: `ai:Get` has `:` and `ai`. */
  separator: '.' | ':' | null
  receiver: string | null
  inString: boolean
  inComment: boolean
  /** By Ctrl+Space. */
  forced: boolean
}

export interface HoverDoc {
  signature?: string
  /** An empty line starts a paragraph. */
  description?: string
  params?: readonly { name: string; format?: string; description?: string; optional?: boolean }[]
  returns?: string
  notes?: readonly string[]
  /** Adds the note that nobody has confirmed it in the game. */
  unverified?: boolean
}

/** The text of a `CodeEditor` as Rust has it. */
export interface CodeDoc<T> {
  /** Which text it is. Another key is another document. */
  key: string
  text: string
  /** Counts up with every change of the document. */
  version: number
  /** Handed back by `oncommit` as it was when typing began. */
  target: T
}

export interface CodeEdit<T> {
  /** With the line ending of the document. */
  text: string
  target: T
  /** The version it was typed over, so that Rust can refuse it when somebody else has changed the document since. */
  version: number
  /**
   * It was also typed over an earlier edit of this editor whose answer isn't there yet. Then it counts too when that edit was
   * the document's last change.
   */
  follows: boolean
}

export interface Refusal {
  message: string
  /** Left out when no place is to blame. */
  at?: Pos
}

export type CommitResult =
  /** The version of the document with this edit in it. If Rust writes the text anew, that comes later with `doc`. */
  | { state: 'applied' | 'unchanged'; version: number }
  /** The text stays in the editor. Without `markers` there is one at `at`. */
  | ({ state: 'refused'; markers?: readonly CodeMarker[] } & Refusal)

export interface EditStatus {
  /** The keyboard is in the editor, its find bar or its menu. */
  focused: boolean
  /** The document doesn't have the text that is shown. Also while it is being sent, and after it was refused. */
  pending: boolean
  /** An edit is on its way. */
  sending: boolean
  refused?: Refusal
}

/** What moved the caret. A host that selects what the caret is in must not do so for `link`, `goto` and `text`. */
export type CaretCause = 'click' | 'keys' | 'typing' | 'find' | 'link' | 'goto' | 'text'

export interface CaretLine {
  line: number
  by: CaretCause
  focused: boolean
  pending: boolean
  doc: TextView
}

export interface CodeEditorProps<T> {
  doc: CodeDoc<T>
  /** Null: plain text. */
  language: Language | null
  /** The name for screen readers. */
  label: string
  /** The caret, selecting, copying and finding still work. Turning it on applies what was typed. */
  readonly?: boolean
  lineNumbers?: boolean
  /** Those of another version than the text is based on are not shown. They move with what is typed. */
  markers?: { version: number; items: readonly CodeMarker[] }
  /**
   * What could stand at the caret, first what fits best; the editor filters and orders it. Asked once for a word, when the
   * list opens. What takes longer joins the list when it is there.
   */
  complete?: (
    context: CompletionContext,
    signal: AbortSignal,
  ) => readonly CompletionItem[] | Promise<readonly CompletionItem[]>
  /** What a name, a number or a whole string means. Asked once the mouse has rested on it. */
  hover?: (word: Word, signal: AbortSignal) => HoverDoc | null | Promise<HoverDoc | null>
  /** What Ctrl+click follows. `test` runs with every move of the mouse while Ctrl is held, so it must not wait for anything. */
  link?: { test(word: Word): boolean; open(word: Word): void }
  /** More entries for the right-click menu, above the editor's own. Null: the click was beside the text. */
  menu?: (word: Word | null) => MenuItem[]
  /**
   * The editor was left, or its text is needed now. Call the API before waiting for anything: then a save that follows has
   * the edit in it. A promise that fails is a refusal. Only a text that is never edited can do without: to forbid editing for a
   * while turn on `readonly`, which applies what was typed, and keep this.
   */
  oncommit?: (edit: CodeEdit<T>) => Promise<CommitResult>
  onstatus?: (status: EditStatus) => void
  /** The caret is on another line, or in a text from outside. */
  oncaretline?: (caret: CaretLine) => void
  /**
   * Text that was never applied is gone: another text took its place, or the editor was closed. Left out: that is told as an
   * error of the window.
   */
  ondiscard?: (edit: CodeEdit<T>, refused?: Refusal) => void
}

export interface GoToOptions {
  /** Left out: after the indentation. */
  column?: number
  /** Waits until this document is shown, unless another one is shown before. */
  key?: string
  /** Takes the keyboard. */
  focus?: boolean
  /** Does nothing while the user is in the editor, for a jump that only follows a selection. */
  unlessFocused?: boolean
}

export interface CodeTextBoxProps<T> {
  /** The text to show. The box never changes it: `oninput` or `oncommit` has to. */
  value: string
  /** What the value belongs to. `oncommit` gets the one from when typing began. */
  target?: T
  /** Which text it is, when there is no target: another one is shown from its start. */
  key?: string
  label: string
  language?: Language | null
  readonly?: boolean
  lineNumbers?: boolean
  wrap?: boolean
  /** Grows with its text between these. `max` is a length of CSS. Left out: it fills its parent. */
  rows?: { min: number; max?: string }
  /**
   * On every edit, and with the old text when Escape puts it back. Keep the text in the page, so that `value` follows at once.
   * `target` is the one `oncommit` gets: it can be another than the one that is selected by now.
   */
  oninput?: (text: string, target: T) => void
  /** The box was left after an edit. A promise shows the reason under the box when it is refused. */
  oncommit?: (text: string, target: T) => unknown
}
