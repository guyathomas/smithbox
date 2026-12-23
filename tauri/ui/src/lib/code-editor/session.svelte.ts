/** Between the text of a script editor and the document in Rust: what is sent when, and which text is shown. */
import { ChangeSet, type ChangeDesc, type Text } from '@codemirror/state'
import type { ViewUpdate } from '@codemirror/view'
import { ApiError } from '$lib/api'
import { t } from '$lib/kit'
import type { Core } from './core.svelte'
import { placed, setMarkers, type PlacedMarker } from './markers'
import { FROM_OUTSIDE } from './replace'
import { lineEnding } from './text'
import type { CodeDoc, CodeEdit, CodeEditorProps, CodeMarker, CommitResult, EditStatus, Refusal } from './types'

/** A text that Rust has, or had. */
interface Known<T> {
  key: string
  version: number
  target: T
  text: Text
  /** The line ending an edit of it gets. */
  ending: string
}

/** An edit on its way. */
interface Flight<T> {
  edit: CodeEdit<T>
  text: Text
  /** What was typed since. */
  since: ChangeDesc
  answer: Promise<CommitResult>
  /** The text it came from is gone, so that a refusal can't be shown in it. */
  orphan: boolean
}

interface Refused<T> {
  refusal: Refusal
  edit: CodeEdit<T>
  text: Text
  since: ChangeDesc
  markers: readonly CodeMarker[]
}

export interface SessionOptions<T> {
  core: Core
  /** The one `core` shows. */
  doc: CodeDoc<T>
  props: () => Pick<CodeEditorProps<T>, 'readonly' | 'oncommit' | 'onstatus' | 'ondiscard'>
  markers: () => CodeEditorProps<T>['markers']
  /** Another document is shown. */
  onother: () => void
}

const AWAY: EditStatus = { focused: false, pending: false, sending: false }

export class Session<T> {
  /** The last text that is known to be in Rust: from outside, or by an edit that was applied. */
  private base: Known<T>
  /** What was typed over it. */
  private since: ChangeDesc
  private flights: Flight<T>[] = []
  private refused?: Refused<T>
  /** A newer text from outside that can't be shown yet. */
  private waiting?: Known<T>
  /** To whom the text belonged when typing began. */
  private typed?: { target: T }
  private told = AWAY
  private received: CodeDoc<T>

  constructor(private readonly options: SessionOptions<T>) {
    this.received = options.doc
    this.base = known(options.doc, this.shown)
    this.since = nothing(this.shown)
    this.mark()
  }

  get key() {
    return this.base.key
  }

  get pending() {
    return !this.shown.eq(this.base.text)
  }

  get refusal(): Refusal | undefined {
    return this.refused?.refusal
  }

  private get shown(): Text {
    return this.options.core.view.state.doc
  }

  /** After every change of the text. */
  updated({ changes }: ViewUpdate, event: string | undefined) {
    if (event === FROM_OUTSIDE) return
    this.typed ??= { target: this.base.target }
    this.since = this.since.composeDesc(changes.desc)
    for (const flight of this.flights) flight.since = flight.since.composeDesc(changes.desc)
    if (this.refused) this.refused.since = this.refused.since.composeDesc(changes.desc)
    if (!this.pending) {
      this.typed = undefined
      // Typed back to what the document has, there is nothing left that was refused
      if (this.refused) {
        this.refused = undefined
        this.mark()
      }
    }
    this.tell()
  }

  /**
   * Sends the text, if Rust doesn't have it yet. The one that is being asked is called before this returns, so that a command
   * after it comes after the edit. Undefined: there is nothing to send.
   */
  send(): Promise<CommitResult> | undefined {
    const { oncommit } = this.options.props()
    const text = this.shown
    const last = this.flights.at(-1)
    if ((last ?? this.base).text.eq(text)) return last?.answer
    if (!oncommit) return undefined
    const edit = this.edit()
    this.typed = undefined
    const flight: Flight<T> = { edit, text, since: nothing(text), answer: undefined!, orphan: false }
    this.flights.push(flight)
    let answer: Promise<CommitResult>
    try {
      answer = Promise.resolve(oncommit(edit))
    } catch (error) {
      answer = Promise.reject(error)
    }
    flight.answer = answer
      .catch((error: unknown): CommitResult => ({ state: 'refused', message: ApiError.from(error).message }))
      .then((result) => {
        this.answered(flight, result)
        return result
      })
    this.tell()
    return flight.answer
  }

  /** The editor was left, or has become read-only. */
  left() {
    void this.send()
    this.settle()
  }

  /** `doc` is another one. */
  receive(doc: CodeDoc<T>) {
    if (doc === this.received) return
    this.received = doc
    const now = known(doc, this.options.core.view.state.toText(doc.text))
    if (now.key !== this.key) {
      this.part()
      this.show(now, false)
      this.options.onother()
    } else this.waiting = now
    this.settle()
  }

  /** Forgets what was typed. */
  discard() {
    if (!this.pending && !this.waiting) return
    this.flights = []
    this.show(this.waiting ?? this.base, true)
    this.settle()
  }

  /** The editor is taken down. */
  end() {
    this.part()
    this.report(AWAY)
  }

  /** `markers` are others, or belong to the text only now. */
  mark() {
    const markers = this.options.markers()
    let found: PlacedMarker[] = []
    const place = (items: readonly CodeMarker[], text: Text, since: ChangeDesc) =>
      items.map((marker) => {
        const { from, to, ...rest } = placed(text, marker)
        const start = since.mapPos(from, 1)
        return { ...rest, from: start, to: Math.max(start, since.mapPos(to, -1)) }
      })
    // As long as an edit is refused, only what is wrong with it counts
    if (this.refused) found = place(this.refused.markers, this.refused.text, this.refused.since)
    // Nor when they belong to the text that Rust has written anew, which isn't shown yet
    else if (markers?.version === this.base.version && this.waiting?.version !== markers.version)
      found = place(markers.items, this.base.text, this.since)
    this.options.core.view.dispatch({ effects: setMarkers.of(found) })
  }

  tell() {
    const { refused } = this
    this.report({
      focused: this.options.core.focused,
      pending: this.pending,
      sending: this.flights.length > 0,
      ...(refused && { refused: refused.refusal }),
    })
  }

  private report(status: EditStatus) {
    const { told } = this
    const same = (Object.keys({ ...told, ...status }) as (keyof EditStatus)[]).every((key) => told[key] === status[key])
    if (same) return
    this.told = status
    this.options.props().onstatus?.(status)
  }

  private edit(): CodeEdit<T> {
    const { version, ending } = this.base
    const text = this.shown
    return {
      text: text.sliceString(0, text.length, ending),
      target: (this.typed ?? this.base).target,
      version,
      follows: this.flights.length > 0,
    }
  }

  private answered(flight: Flight<T>, result: CommitResult) {
    if (flight.orphan) {
      if (result.state === 'refused') this.lose(flight.edit, refusalOf(result))
      return
    }
    const at = this.flights.indexOf(flight)
    if (at < 0) return
    this.flights = this.flights.slice(at + 1)
    if (result.state !== 'refused') {
      this.base = { ...this.base, version: result.version, text: flight.text }
      this.since = flight.since
      this.refused = undefined
    } else if (!this.flights.length && this.pending) {
      // The text of a later edit has this one in it, and its own answer
      const { edit, text, since } = flight
      const refusal = refusalOf(result)
      const { at, message } = refusal
      const markers = result.markers ?? (at ? [{ ...at, severity: 'error' as const, message }] : [])
      this.refused = { refusal, edit, text, since, markers }
    }
    if (!this.pending) this.refused = undefined
    this.settle()
  }

  /** Brings everything in line with what is known by now. */
  private settle() {
    this.take()
    this.mark()
    this.tell()
  }

  /** Takes the text from outside, as soon as that takes nothing away from under the user's hands. */
  private take() {
    const { waiting, base } = this
    // The answer says whether the edit is in it
    if (!waiting || this.flights.length) return
    if (waiting.version < base.version) {
      this.waiting = undefined
    } else if (waiting.text.eq(this.shown)) {
      this.base = waiting
      this.since = nothing(this.shown)
      this.waiting = this.refused = this.typed = undefined
    } else if (waiting.text.eq(base.text)) {
      this.base = waiting
      this.waiting = undefined
    } else if (!this.options.core.focused || this.options.props().readonly) {
      // This editor's own edit, only written anew by Rust: what was typed after it still counts
      if (this.pending && waiting.version === base.version) return
      if (this.pending) this.lose(this.refused?.edit ?? this.edit(), this.refused?.refusal)
      this.show(waiting, true)
    }
  }

  private show(known: Known<T>, rewritten: boolean) {
    this.base = known
    this.since = nothing(known.text)
    this.waiting = this.refused = this.typed = undefined
    this.options.core.replace(known.text, rewritten)
  }

  /** What was typed goes to its document, although it isn't shown any more. What was refused already is given up. */
  private part() {
    const { refused } = this
    if (refused && !this.flights.length && refused.text.eq(this.shown)) this.lose(refused.edit, refused.refusal)
    else if (this.pending && !this.options.props().oncommit) this.lose(this.edit(), undefined)
    else void this.send()
    const last = this.flights.at(-1)
    if (last) last.orphan = true
    this.flights = []
  }

  private lose(edit: CodeEdit<T>, refusal: Refusal | undefined) {
    const { ondiscard } = this.options.props()
    if (ondiscard) ondiscard(edit, refusal)
    // Nobody else tells the user, so it goes to the window's unhandledrejection
    else void Promise.reject(new Error(refusal?.message ?? t('CODE_Not_Applied')))
  }
}

const known = <T>({ key, version, target, text: written }: CodeDoc<T>, text: Text): Known<T> => ({
  key,
  version,
  target,
  text,
  ending: lineEnding(written),
})
const nothing = (text: Text): ChangeDesc => ChangeSet.empty(text.length).desc
const refusalOf = ({ message, at }: Refusal): Refusal => (at ? { message, at } : { message })
