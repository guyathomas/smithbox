/** The list of suggestions: when it opens, what is in it, and what taking one does (CodeEditorWidget.Completion.cs). */
import { isolateHistory } from '@codemirror/commands'
import type { EditorView, ViewUpdate } from '@codemirror/view'
import type { Anchor } from '$lib/kit'
import { withCtrl } from './links'
import { contextAt, rank } from './ranking'
import { settings } from './settings.svelte'
import { isDigit, isNameChar } from './text'
import { languageOf } from './tokens'
import type { CodeEditorProps, CompletionContext, CompletionItem } from './types'
import { Words } from './words'

/** How many rows are seen at once. */
export const ROWS = 10

/** One word being typed. The host is asked once for it. */
interface Asked {
  word: string
  abort: AbortController
  items: readonly CompletionItem[]
  waiting: boolean
  forced: boolean
}

export class Completion {
  /** None: there is no list. */
  items = $state.raw<readonly CompletionItem[]>([])
  index = $state(0)
  /** Where the word starts. */
  private from = 0
  private asked?: Asked
  private words?: Words

  constructor(
    private readonly view: () => EditorView,
    private readonly source: () => CodeEditorProps<unknown>['complete'],
  ) {}

  get shown() {
    return this.items.length > 0
  }

  readonly anchor = (): Anchor | undefined => this.view().coordsAtPos(this.from, 1) ?? undefined

  /** After every change of the text or the caret. */
  updated(update: ViewUpdate) {
    if (update.docChanged) this.words?.change(update.changes, update.startState.doc, update.state.doc)
    if (update.view.composing) return
    const typed = update.transactions.filter((tr) => tr.docChanged && tr.isUserEvent('input.type')).at(-1)
    if (typed) {
      let last = ''
      typed.changes.iterChanges(
        (_fromA, _toA, _fromB, _toB, text) => (last = text.line(text.lines).text.at(-1) ?? '\n'),
      )
      this.typed(last)
    } else if (this.asked && (update.docChanged || update.selectionSet)) this.refresh(false, false)
  }

  /** A quote may start a string that the host has names for. */
  typed(char: string) {
    if (isNameChar(char) || (char && ':."\''.includes(char))) this.refresh(true, false)
    else this.close()
  }

  /** Ctrl+Space. Also without letters, in strings and comments, and for a word that is complete. */
  force() {
    this.refresh(true, true)
  }

  close() {
    this.asked?.abort.abort()
    this.asked = undefined
    this.hide()
  }

  /** The keys of the list, before those of the text. */
  key(event: KeyboardEvent): boolean {
    if (!this.shown || withCtrl(event)) return false
    const last = this.items.length - 1
    switch (event.key) {
      case 'Escape':
        this.close()
        return true
      case 'Enter':
      case 'Tab':
        // Held down it goes on as a line break
        if (event.repeat) return false
        this.accept(this.index)
        return true
      case 'ArrowUp':
        this.index = this.index === 0 ? last : this.index - 1
        return true
      case 'ArrowDown':
        this.index = this.index === last ? 0 : this.index + 1
        return true
      case 'PageUp':
        this.index = Math.max(0, this.index - (ROWS - 1))
        return true
      case 'PageDown':
        this.index = Math.min(last, this.index + ROWS - 1)
        return true
    }
    return false
  }

  /** Replaces the whole word, also what is behind the caret. */
  accept(index: number) {
    const item = this.items[index]
    if (!item) return
    const view = this.view()
    const { from } = this
    const line = view.state.doc.lineAt(from)
    let to = view.state.selection.main.head
    while (to < line.to && isNameChar(line.text[to - line.from]!)) to++
    this.close()
    // So that undoing leaves the word selected
    view.dispatch({ selection: { anchor: from, head: to } })
    const insert = view.state.toText(item.insert ?? item.label)
    view.dispatch({
      changes: { from, to, insert },
      selection: { anchor: from + insert.length },
      annotations: isolateHistory.of('full'),
      userEvent: 'input.complete',
      scrollIntoView: true,
    })
  }

  private hide() {
    if (this.shown) this.items = []
    this.index = 0
  }

  private refresh(mayOpen: boolean, forced: boolean) {
    const { state } = this.view()
    const { main, ranges } = state.selection
    const on = settings.Interface_CodeEditor_AutoComplete && !state.readOnly
    if (!on || ranges.length > 1 || !main.empty) return this.close()
    const context = contextAt(state, main.head, forced)
    const { prefix, separator } = context
    const special = context.inString || context.inComment
    if (!forced) {
      if ((special && !this.source()) || (prefix && isDigit(prefix[0]!))) return this.close()
      const empty = !prefix && separator === null && !special
      const enough = special || separator !== null || prefix.length >= 2
      if (this.shown ? empty : !mayOpen || !enough) {
        // Going back in a word doesn't open the list, but what was asked for it still counts
        if (this.shown || wordOf(context) !== this.asked?.word) this.close()
        return
      }
    }
    this.from = state.doc.lineAt(main.head).from + context.start
    if (wordOf(context) !== this.asked?.word) this.askHost(context)
    this.asked!.forced = forced
    this.fill(context, this.asked!)
  }

  private askHost(context: CompletionContext) {
    this.asked?.abort.abort()
    const abort = new AbortController()
    const asked: Asked = { word: wordOf(context), abort, items: [], waiting: false, forced: context.forced }
    this.asked = asked
    const failed = (error: unknown) => {
      asked.waiting = false
      // Nobody waits for it, so it goes to the window's unhandledrejection
      if (!abort.signal.aborted) void Promise.reject(error)
    }
    try {
      const answer = this.source()?.(context, abort.signal) ?? []
      if (!(answer instanceof Promise)) {
        asked.items = answer
        return
      }
      asked.waiting = true
      answer.then((items) => {
        asked.items = items
        asked.waiting = false
        // What comes late joins the list, or opens it
        if (this.asked === asked) this.refresh(true, asked.forced)
      }, failed)
    } catch (error) {
      failed(error)
    }
  }

  private fill(context: CompletionContext, asked: Asked) {
    const { doc, caret, start, end, prefix, inString, inComment } = context
    const word = doc.line(caret.line).slice(start, end)
    const special = inString || inComment
    let items = rank(special ? asked.items : this.all(context, word, asked.items), prefix)
    // In a string everything, when it was asked for and the host has nothing
    if (!items.length && special && asked.forced && !asked.waiting) {
      items = rank(this.all(context, word, asked.items), prefix)
    }
    if (!items.length || (!asked.forced && items.length === 1 && items[0]!.label === word)) return this.hide()
    const chosen = this.items[this.index]?.label
    this.index = Math.max(
      0,
      items.findIndex(({ label }) => label === chosen),
    )
    this.items = items
  }

  /** What the host has comes first: of two with the same name the first one counts. */
  private *all(
    { separator, receiver }: CompletionContext,
    word: string,
    fromHost: readonly CompletionItem[],
  ): Generator<CompletionItem> {
    yield* fromHost
    const { state } = this.view()
    this.words ??= new Words(state.doc)
    const member = separator !== null
    if (!member) yield* state.facet(languageOf)?.completions ?? []
    const kind = separator === ':' ? 'method' : member ? 'function' : 'word'
    for (const [label, count] of member ? this.words.membersOf(receiver) : this.words.all) {
      // The word that is being typed is in the text too
      if (label !== word || count > 1) yield { label, kind }
    }
  }
}

const wordOf = ({ caret, start, separator, receiver, inString, inComment }: CompletionContext) =>
  JSON.stringify([caret.line, start, separator, receiver, inString, inComment])
