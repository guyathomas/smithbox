/** Descriptions of what the mouse rests on, and the messages of markers. */
import type { EditorView } from '@codemirror/view'
import { t, type Anchor } from '$lib/kit'
import { boxOf, charAt, sameHit, wordAt, type Hit } from './hits'
import { markersOf, type PlacedMarker } from './markers'
import { settings } from './settings.svelte'
import type { CodeEditorProps, HoverDoc } from './types'

/** How long the mouse has to rest on a word. */
const REST = 350
/** Long enough to get from the word into the box below it. */
const GRACE = 150
/** How far beside a line under the text its message still shows. In pixels. */
const NEAR = 2

interface Shown {
  anchor: () => Anchor | undefined
  doc?: HoverDoc
  messages: readonly PlacedMarker[]
}

export class Hover {
  shown = $state.raw<Shown>()
  private word: Hit | null = null
  private rest?: ReturnType<typeof setTimeout>
  private leave?: ReturnType<typeof setTimeout>
  private asked?: AbortController

  constructor(
    private readonly view: () => EditorView,
    private readonly ask: () => CodeEditorProps<unknown>['hover'],
    /** Something else is there: a list, a menu, a link. */
    private readonly busy: () => boolean,
  ) {}

  /** Over the text or the numbers beside it. */
  move(event: MouseEvent) {
    if (event.buttons || this.busy()) return this.close()
    const view = this.view()
    const beside = (event.target as Element).closest('.cm-gutters')
    const at = beside ? null : charAt(view, event.clientX, event.clientY)
    const word = at === null ? null : wordAt(view.state, at)
    const messages = beside ? this.ofLine(event.clientY) : this.under(event)
    const same = sameHit(word, this.word)
    const known = this.shown?.messages ?? []
    if (same && messages.length === known.length && messages.every((marker, index) => marker === known[index])) {
      if (word || messages.length) clearTimeout(this.leave)
      return
    }
    if (!same) this.forget()
    this.word = word
    const doc = same ? this.shown?.doc : undefined
    if (messages.length || doc) {
      clearTimeout(this.leave)
      const { from, to } = word ?? messages[0]!
      const box = beside?.getBoundingClientRect()
      const block = view.lineBlockAt(from)
      const row = { top: view.documentTop + block.top, bottom: view.documentTop + block.bottom }
      this.shown = {
        anchor: () => (box ? { left: box.left, right: box.right, ...row } : boxOf(this.view(), from, to)),
        doc,
        messages,
      }
    } else this.hideSoon()
    if (!same && word) this.rest = setTimeout(() => void this.describe(word), REST)
  }

  /** The mouse is in the box, which stays then. */
  enter() {
    clearTimeout(this.leave)
  }

  hideSoon() {
    clearTimeout(this.leave)
    if (!this.shown) return
    this.leave = setTimeout(() => {
      this.shown = undefined
    }, GRACE)
  }

  /** The mouse has left the editor. */
  out() {
    this.forget()
    this.word = null
    this.hideSoon()
  }

  close() {
    this.forget()
    clearTimeout(this.leave)
    this.word = null
    this.shown = undefined
  }

  private forget() {
    clearTimeout(this.rest)
    this.asked?.abort()
    this.asked = undefined
  }

  private async describe(hit: Hit) {
    const { word } = hit
    const ask = this.ask()
    const isName = word.isWord && word.kind !== 'comment'
    if (!ask || !settings.Interface_CodeEditor_HoverDocs || (!isName && word.kind !== 'string')) return
    const asked = new AbortController()
    this.asked = asked
    let doc: HoverDoc | null
    try {
      doc = await ask(word, asked.signal)
    } catch (error) {
      if (asked.signal.aborted) return
      // Nobody waits for it, so it goes to the window's unhandledrejection
      throw new Error(t('CODE_Hover_Failed', word.text), { cause: error })
    }
    if (!doc || asked.signal.aborted) return
    clearTimeout(this.leave)
    this.shown = {
      anchor: () => boxOf(this.view(), hit.from, hit.to),
      doc,
      messages: this.shown?.messages ?? [],
    }
  }

  private under({ clientX, clientY, target }: MouseEvent): PlacedMarker[] {
    const { state } = this.view()
    const all = state.field(markersOf)
    if (!all.length) return []
    if ((target as Element).closest('.code-marker-end')) {
      const at = state.doc.lineAt(this.view().posAtDOM(target as Element)).to
      return all.filter(({ from, to }) => from === to && from === at)
    }
    const near = [clientX, clientX - NEAR, clientX + NEAR].map((x) => charAt(this.view(), x, clientY))
    return all.filter(({ from, to }) => near.some((at) => at !== null && at >= from && at < to))
  }

  private ofLine(y: number): PlacedMarker[] {
    const view = this.view()
    const block = view.lineBlockAtHeight(y - view.documentTop)
    const line = view.state.doc.lineAt(block.from)
    return view.state.field(markersOf).filter(({ from }) => from >= line.from && from <= line.to)
  }
}
