<!-- The text of a script. It is applied when the editor is left, and stays as long as it is refused. -->
<script lang="ts" generics="T">
  import { onDestroy, untrack } from 'svelte'
  import { joinEdits } from '$lib/kit'
  import { EditorView } from '@codemirror/view'
  import { Core, eventOf } from './core.svelte'
  import { register } from './registry'
  import { FROM_OUTSIDE } from './replace'
  import { Session } from './session.svelte'
  import Surface from './Surface.svelte'
  import { indentOf, offsetAt, posAt, viewOf } from './text'
  import type { CaretCause, CodeDoc, CodeEditorProps, CommitResult, GoToOptions, Pos, TextView } from './types'

  const props: CodeEditorProps<T> = $props()

  // Copies, because a page may change its own in place
  const doc = $derived.by((): CodeDoc<T> => {
    const { key, text, version, target } = props.doc
    return { key, text, version, target: $state.snapshot(target) as T }
  })
  const markers = $derived($state.snapshot(props.markers))

  const given = () => ({
    label: props.label,
    language: props.language,
    readonly: props.readonly ?? false,
    lineNumbers: props.lineNumbers ?? true,
    wrap: false,
  })

  /** Where to go if this document is shown next. */
  let jump: { line: number; options: GoToOptions } | undefined
  let caretLine = 0

  const core = new Core({
    text: untrack(() => doc.text),
    given: () => untrack(given),
    script: () => props,
    onupdate(update) {
      const event = eventOf(update)
      if (update.docChanged) session.updated(update, event)
      const line = lineOf()
      if (line === caretLine && event !== FROM_OUTSIDE) return
      caretLine = line
      tellLine(causeOf(event))
    },
    onfocus(focused) {
      if (!focused) session.left()
      session.tell()
    },
  })

  const { view } = core
  const lineOf = () => view.state.doc.lineAt(view.state.selection.main.head).number - 1

  const session: Session<T> = new Session<T>({
    core,
    doc: untrack(() => doc),
    props: () => props,
    markers: () => markers,
    onother() {
      const asked = jump
      jump = undefined
      if (asked?.options.key === session.key) goTo(asked.line, asked.options)
    },
  })

  function causeOf(event = ''): CaretCause {
    if (event === 'select.pointer') return 'click'
    if (event === 'select.search') return 'find'
    if (event === 'select.link') return 'link'
    if (event === 'select.goto') return 'goto'
    if (event === FROM_OUTSIDE) return 'text'
    return event.startsWith('select') || event === 'fold' ? 'keys' : 'typing'
  }

  function tellLine(by: CaretCause) {
    const { doc } = view.state
    props.oncaretline?.({ line: caretLine, by, focused: core.focused, pending: session.pending, doc: viewOf(doc) })
  }

  // Before the text can't be changed any more, and in the order in which the host changed them
  let wasReadonly = untrack(() => props.readonly ?? false)
  $effect.pre(() => {
    const now = props.readonly ?? false
    if (now && !wasReadonly) untrack(() => session.left())
    wasReadonly = now
  })

  $effect(() => {
    const now = doc
    untrack(() => session.receive(now))
  })

  $effect(() => {
    void markers
    untrack(() => session.mark())
  })

  const stops = [
    joinEdits({ finish: () => void session.send(), cancel() {} }),
    register({
      key: () => session.key,
      pending: () => session.pending,
      refused: () => session.refusal?.message,
      flush: () => session.send(),
    }),
  ]

  onDestroy(() => {
    for (const stop of stops) stop()
    // WebKit sends no blur for what is taken out of the page
    session.end()
    core.destroy()
  })

  /**
   * The caret goes to a line, from 0, which is shown a little above the middle. The keyboard stays where it is. While the
   * editor is hidden it waits. A newer call takes its place, and another document ends it.
   */
  export function goTo(line: number, options: GoToOptions = {}) {
    jump = undefined
    const { column, key = session.key, focus: take, unlessFocused } = options
    if (unlessFocused && core.focused) return
    if (key !== session.key) {
      jump = { line, options }
      return
    }
    core.once(() => {
      const { doc } = view.state
      const row = doc.line(Math.max(1, Math.min(line + 1, doc.lines)))
      const at = offsetAt(doc, { line, column: column ?? indentOf(row.text).length })
      view.dispatch({
        selection: { anchor: at },
        effects: EditorView.scrollIntoView(at, { y: 'start', yMargin: 0.4 * view.scrollDOM.clientHeight }),
        userEvent: 'select.goto',
      })
      if (take) view.focus()
    })
  }

  export function focus() {
    view.focus()
  }

  /** Applies what was typed, also when it was refused before. The keyboard stays. Undefined: there was nothing. */
  export function flush(): Promise<CommitResult> | undefined {
    return session.send()
  }

  /** Forgets what was typed and shows the document. */
  export function discard() {
    session.discard()
  }

  export function text(): TextView {
    return viewOf(view.state.doc)
  }

  export function caret(): Pos {
    return posAt(view.state.doc, view.state.selection.main.head)
  }
</script>

<Surface {core} given={given()} />
