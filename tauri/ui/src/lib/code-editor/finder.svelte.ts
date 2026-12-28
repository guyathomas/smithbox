/** The find bar's state and commands (CodeEditorWidget.cs). */
import { isolateHistory } from '@codemirror/commands'
import { EditorSelection, StateEffect, StateField, type Text } from '@codemirror/state'
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view'
import { t } from '$lib/kit'
import { findPlain, firstFrom, indexOf, lastBefore, nextFrom, NO_MATCHES, type Matches, type Query } from './find'
import { Expressions, type Found } from './expressions'
import { posAt } from './text'

const showMatches = StateEffect.define<Matches>()

/** Those that are drawn. `fresh`: they are of this very text; the ones of an expression come a moment after an edit. */
const drawn = StateField.define<{ matches: Matches; fresh: boolean }>({
  create: () => ({ matches: NO_MATCHES, fresh: true }),
  update(value, tr) {
    for (const effect of tr.effects) if (effect.is(showMatches)) return { matches: effect.value, fresh: true }
    return tr.docChanged && value.matches.from.length ? { ...value, fresh: false } : value
  },
})

const mark = Decoration.mark({ class: 'code-match' })

function visible(view: EditorView): DecorationSet {
  const { matches } = view.state.field(drawn)
  const found = []
  let next = 0
  for (const { from, to } of view.visibleRanges) {
    next = Math.max(next, firstFrom(matches, from) - 1, 0)
    for (; next < matches.from.length && matches.from[next]! <= to; next++) {
      found.push(mark.range(matches.from[next]!, matches.to[next]!))
    }
  }
  return Decoration.set(found)
}

export const matchMarks = [
  drawn,
  ViewPlugin.fromClass(
    class {
      decorations: DecorationSet = Decoration.none
      update(update: ViewUpdate) {
        const { matches, fresh } = update.state.field(drawn)
        if (!fresh) this.decorations = this.decorations.map(update.changes)
        else if (update.viewportChanged || matches !== update.startState.field(drawn).matches) {
          this.decorations = visible(update.view)
        }
      }
    },
    { decorations: (plugin) => plugin.decorations },
  ),
]

interface Search {
  doc: Text
  key: string
  /** Null: something else is looked for by now. */
  found: Promise<Found | null> | Found
}

/** macOS reserves Command+H for Hide. The menu, CodeMirror and the find bar share the replacement shortcut. */
function replaceShortcut() {
  const mac = navigator.platform.startsWith('Mac')
  return {
    key: mac ? 'Cmd-Shift-h' : 'Ctrl-h',
    label: mac ? 'Cmd+Shift+H' : 'Ctrl+H',
    matches: ({ key, ctrlKey, metaKey, shiftKey, altKey }: KeyboardEvent) =>
      key.toLowerCase() === 'h' &&
      !altKey &&
      (mac ? metaKey && shiftKey && !ctrlKey : ctrlKey && !shiftKey && !metaKey),
  }
}

export class Finder {
  readonly replaceShortcut = replaceShortcut()

  open = $state(false)
  replacing = $state(false)
  query = $state<Query>({ text: '', matchCase: false, wholeWord: false, regex: false })
  replacement = $state('')
  /** Why the expression can't be used. */
  problem = $state('')
  /** How many `replaceAll` has replaced, until something else happens. */
  replaced = $state<number>()
  count = $state(0)
  /** Which match is selected, from 0. */
  current = $state(-1)
  /** Counts up when the field shall take the keyboard. */
  asked = $state(0)

  /** Where typing in the field looks from, so that a longer query stays at the same place. */
  private origin = 0
  private search?: Search
  private matches: Matches = NO_MATCHES
  private readonly expressions = new Expressions()

  constructor(private readonly view: () => EditorView) {}

  /** What the C# shows beside the options. */
  get status(): string {
    if (this.replaced !== undefined) return t('CODE_Find_Status_Replaced', this.replaced)
    if (!this.query.text) return ''
    if (this.problem) return t('CODE_Find_Status_Invalid')
    if (!this.count) return t('CODE_Find_Status_None')
    return this.current >= 0
      ? t('CODE_Find_Status_Current', this.current + 1, this.count)
      : t('CODE_Find_Status_Found', this.count)
  }

  /** From the text. A selection within a line is what is looked for. */
  show(replacing: boolean) {
    const { state } = this.view()
    const { from, to, empty } = state.selection.main
    // One that is a match says less than the expression that found it
    const isMatch = this.query.regex && this.current >= 0
    if (!empty && !isMatch && posAt(state.doc, from).line === posAt(state.doc, to).line) {
      this.query = { ...this.query, text: state.sliceDoc(from, to) }
    }
    this.origin = from
    this.open = true
    this.ask(replacing)
    void this.refresh()
  }

  /** From the bar itself. */
  ask(replacing: boolean) {
    this.replacing = replacing
    this.replaced = undefined
    this.asked++
  }

  /** What is looked for and how stays, for F3 and for the next time. */
  close() {
    if (!this.open) return
    this.open = false
    this.replacing = false
    this.replaced = undefined
    this.view().focus()
    this.view().dispatch({ effects: showMatches.of(NO_MATCHES) })
  }

  /** What was typed in the field, or an option. Goes to the first match from where the search began. */
  async change(query: Partial<Query>) {
    this.query = { ...this.query, ...query }
    this.replaced = undefined
    const matches = await this.still(this.refresh())
    if (matches) this.select(matches, nextFrom(matches, this.origin))
  }

  async step(forward: boolean) {
    if (!this.query.text) {
      if (!this.open) this.show(false)
      return
    }
    this.replaced = undefined
    const matches = await this.still(this.refresh())
    if (!matches) return
    const { from, to } = this.view().state.selection.main
    const index = forward ? nextFrom(matches, to) : lastBefore(matches, from)
    this.select(matches, index)
    if (index >= 0) this.origin = matches.from[index]!
  }

  /** Replaces the match that is selected, and goes on. Goes to the next one when none is. */
  async replace() {
    const matches = await this.still(this.refresh())
    if (!matches) return
    const { from, to } = this.view().state.selection.main
    const index = indexOf(matches, from, to)
    if (index < 0) return this.step(true)
    const texts = await this.still(this.replacements())
    if (!texts || this.view().state.readOnly) return
    const insert = this.view().state.toText(texts(index))
    this.view().dispatch({
      changes: { from, to, insert },
      selection: { anchor: from + insert.length },
      annotations: isolateHistory.of('full'),
      userEvent: 'input.replace',
    })
    await this.step(true)
  }

  /** All in one step. */
  async replaceAll() {
    const matches = await this.refresh()
    if (!matches?.from.length) return
    const texts = await this.replacements()
    const { state } = this.view()
    if (!texts || state.readOnly) return
    const changes = Array.from(matches.from, (from, index) => ({
      from,
      to: matches.to[index]!,
      insert: state.toText(texts(index)),
    }))
    this.view().dispatch({ changes, annotations: isolateHistory.of('full'), userEvent: 'input.replace.all' })
    this.replaced = changes.length
  }

  updated(update: ViewUpdate) {
    if (update.docChanged) this.replaced = undefined
    if (update.docChanged && this.open) void this.refresh()
    else if (update.docChanged || update.selectionSet) this.locate()
  }

  end() {
    this.expressions.end()
  }

  /** An expression takes a moment. Null: meanwhile the caret has moved, or the bar was closed. */
  private async still<R>(answer: Promise<R | null>): Promise<R | null> {
    const { open } = this
    const { selection } = this.view().state
    const found = await answer
    return this.open === open && this.view().state.selection === selection ? found : null
  }

  /** Searches again if the text or the question is another one. Null: overtaken, or there is nothing to go by. */
  private async refresh(): Promise<Matches | null> {
    const { doc } = this.view().state
    const query = { ...this.query }
    const key = JSON.stringify(query)
    if (this.search?.doc !== doc || this.search.key !== key) {
      const found = !query.regex
        ? { matches: findPlain(doc.toString(), query) }
        : query.text
          ? this.expressions.find(doc, query)
          : { matches: NO_MATCHES }
      this.search = { doc, key, found }
      // At once, so that the marks aren't behind the text
      if (!(found instanceof Promise)) this.take(found)
    }
    const { search } = this
    const found = await search.found
    if (!found || this.search !== search || this.view().state.doc !== doc) return null
    if (search.found instanceof Promise) {
      search.found = found
      this.take(found)
    }
    this.draw()
    return found.problem ? null : found.matches
  }

  private take({ matches, problem }: Found) {
    this.matches = matches
    this.problem = problem === undefined ? '' : problem || t('CODE_Find_Too_Slow')
    this.count = matches.from.length
    this.locate()
    this.draw()
  }

  /** Without the bar the matches can be gone through, but aren't seen. */
  private draw() {
    const matches = this.open ? this.matches : NO_MATCHES
    const { state } = this.view()
    if (state.field(drawn).matches !== matches || !state.field(drawn).fresh) {
      this.view().dispatch({ effects: showMatches.of(matches) })
    }
  }

  private locate() {
    const { doc, selection } = this.view().state
    this.current = this.search?.doc === doc ? indexOf(this.matches, selection.main.from, selection.main.to) : -1
  }

  /** What each match becomes. Null: overtaken by an edit. */
  private async replacements(): Promise<((index: number) => string) | null> {
    const { replacement } = this
    if (!this.query.regex) return () => replacement
    const { doc } = this.view().state
    const found = await this.expressions.find(doc, { ...this.query }, replacement)
    if (!found?.replacements || this.view().state.doc !== doc) return null
    return (index) => found.replacements![index]!
  }

  private select(matches: Matches, index: number) {
    if (index < 0) return
    const range = EditorSelection.range(matches.from[index]!, matches.to[index]!)
    const view = this.view()
    view.dispatch({
      selection: range,
      effects: EditorView.scrollIntoView(range, { xMargin: 4 * view.defaultCharacterWidth }),
      userEvent: 'select.search',
    })
  }
}
