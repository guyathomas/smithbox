<!-- A field for longer text, with the rules of the kit's TextArea and what the script editor can do: undo, finding, several
     carets, colours. Tab goes on to the next field. -->
<script lang="ts" generics="T = undefined">
  import type { Text } from '@codemirror/state'
  import { onDestroy, untrack } from 'svelte'
  import { ApiError } from '$lib/api'
  import { joinEdits } from '$lib/kit'
  import { newId } from '$lib/kit/focus'
  import { Core, eventOf } from './core.svelte'
  import { FROM_OUTSIDE } from './replace'
  import Surface from './Surface.svelte'
  import { lineEnding } from './text'
  import type { CodeTextBoxProps } from './types'

  let {
    value,
    target,
    key,
    label,
    language = null,
    readonly = false,
    lineNumbers = false,
    wrap = false,
    rows,
    oninput,
    oncommit,
  }: CodeTextBoxProps<T> = $props()

  /** How long the box shows the text it sent while the new value is on its way, as in the kit. */
  const SETTLE = 300
  /** What the text belongs to. Another one is another text. */
  const whose = $derived(JSON.stringify([key, target]))
  let shown = untrack(() => whose)

  interface Edit {
    target: T
    ending: string
    /** The text from before it, and from before those that were refused. */
    before: Text
  }
  /** What is being typed, since the box was entered or its text was applied. */
  let typed: (Edit & { start: Text }) | undefined
  /** The last edit that was sent, until its value is there. When it was refused it stays, so that it can be corrected. */
  let sent: (Edit & { value: string; error?: string }) | undefined
  let settling: ReturnType<typeof setTimeout> | undefined
  let gone = false
  /** Why the text isn't applied. */
  let problem = $state<string>()
  const id = newId('error')
  const given = $derived({ label, language, readonly, lineNumbers, wrap, problem: problem ? id : undefined })

  const core = new Core({
    text: untrack(() => value),
    given: () => untrack(() => given),
    onupdate(update) {
      if (!update.docChanged || eventOf(update) === FROM_OUTSIDE) return
      typed ??= {
        start: update.startState.doc,
        before: sent?.error !== undefined ? sent.before : update.startState.doc,
        ending: lineEnding(value),
        target: $state.snapshot(target) as T,
      }
      problem = undefined
      oninput?.(written(update.state.doc, typed.ending), typed.target)
    },
    onfocus(focused) {
      if (!focused) finish(false)
    },
    onescape: () => cancel(),
  })
  const { view } = core

  const written = (text: Text, ending: string) => text.sliceString(0, text.length, ending)

  /** Applies what was typed. `again`: also what was refused and not changed since. */
  function finish(again: boolean) {
    const done = typed
    typed = undefined
    if (done && !view.state.doc.eq(done.start)) send(done)
    else if (again && sent?.error !== undefined) send(sent)
    follow()
  }

  function send({ target, ending, before }: Edit) {
    const { doc } = view.state
    forget()
    // A refused text that is put back needs no edit
    if (doc.eq(before)) return
    const result = oncommit?.(written(doc, ending), target)
    // Nobody is left to show a failure, so it goes to the window's unhandledrejection
    if (gone || !(result instanceof Promise)) return
    const mine: typeof sent = { target, ending, before, value }
    sent = mine
    result.then(
      () => {
        if (sent !== mine) return
        settling = setTimeout(() => {
          forget()
          follow()
        }, SETTLE)
      },
      (error: unknown) => {
        if (gone || sent !== mine) throw error
        mine.error = ApiError.from(error).message
        follow()
      },
    )
  }

  function forget() {
    clearTimeout(settling)
    sent = undefined
  }

  /** Gives up what was typed or refused. False: there was nothing. */
  function cancel(): boolean {
    const edit = typed ?? (sent?.error === undefined ? undefined : sent)
    if (!edit) return false
    const { target, ending, before } = edit
    typed = undefined
    if (sent?.error !== undefined) forget()
    if (!before.eq(view.state.doc)) {
      core.replace(before, true)
      oninput?.(written(before, ending), target)
    }
    follow()
    return true
  }

  /**
   * Shows the value, unless something is typed over it, or the edit that was sent isn't in it yet. The text of the same target
   * isn't changed under the user's hands.
   */
  function follow() {
    if (gone || typed) return
    const other = shown !== whose
    const text = view.state.toText(value)
    // It can also be the edit before that one, which arrives only now
    if (sent && !other && text.eq(sent.before)) sent.value = value
    if (other || (sent?.value !== value && (!core.focused || readonly))) {
      const lost = !text.eq(view.state.doc) && sent?.error
      forget()
      shown = whose
      if (other || !text.eq(view.state.doc)) core.replace(text, !other)
      // The box can't show it any more, so it goes to the window's unhandledrejection
      if (lost) void Promise.reject(new Error(lost))
    }
    problem = sent?.error
  }

  let wasReadonly = untrack(() => readonly)
  $effect.pre(() => {
    if (readonly && !wasReadonly) untrack(() => finish(false))
    wasReadonly = readonly
  })

  $effect(() => {
    void [value, whose]
    untrack(follow)
  })

  const stop = joinEdits({
    finish: () => finish(true),
    cancel: () => {
      if (core.focused) cancel()
    },
  })

  onDestroy(() => {
    stop()
    gone = true
    clearTimeout(settling)
    // WebKit sends no blur for what is taken out of the page
    finish(false)
    core.destroy()
  })

  export function focus() {
    view.focus()
  }
</script>

<div class={['box', { fills: !rows }]} style:--least={rows?.min} style:--most={rows?.max}>
  <div class={['frame', { invalid: problem }]}>
    <Surface {core} {given} class="code-box" />
  </div>
  {#if problem}<span class="kit-message" role="alert" {id}>{problem}</span>{/if}
</div>

<style>
  .box {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }

  .fills {
    height: 100%;
    min-height: 0;
  }

  .frame {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--kit-line);
  }

  .fills > .frame {
    flex: 1;
  }

  .frame:focus-within {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }

  .invalid {
    border-color: var(--ImGui_ErrorInput_Background);
    outline-color: var(--ImGui_ErrorInput_Background);
  }

  .frame :global(.code-box) {
    background: var(--ImGui_Input_Background);
  }

  .frame :global(.cm-gutters) {
    min-height: 100%;
    background:
      linear-gradient(var(--ImGui_Input_Background) 0 0), linear-gradient(var(--ImGui_ChildBg) 0 0), var(--ImGui_MainBg);
  }

  .box:not(.fills) :global(.code-box) {
    height: auto;
  }

  /* Grows with its text */
  .box:not(.fills) :global(.cm-editor) {
    height: auto;
    max-height: var(--most, max(10.7rem, 50vh));
  }

  .box:not(.fills) :global(.cm-content) {
    min-height: calc(var(--least) * 1.35em + 0.3rem);
  }
</style>
