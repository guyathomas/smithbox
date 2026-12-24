<!-- The Code window: the ESD of the view as a script (`EsdCodeView.cs`). What is typed is applied when the editor is left. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import type { CaretLine, CompletionContext, CompletionItem, Word } from '$lib/code-editor'
  import { EmptyState, ErrorPanel, Progress, t } from '$lib/kit'
  import { ScriptWindow, type ScriptEdit } from '$lib/script-window'
  import { run, statesOutdated, useEsd } from '../ui/shared.svelte'
  import { esd as language, gotoAt, isMachine, lineOf, placeAt, type Place } from './language'

  const esd = useEsd()
  const { api, view } = esd
  const panel = $derived(esd.panel)
  const answer = resource(() => api.call('esd/code/text', { view: view.view }), {
    outdated: statesOutdated(api.id, () => view.view),
  })
  /** Null while the file is read. */
  const text = $derived(answer.value)
  const file = $derived(panel?.file?.file)
  const words = resource(
    () => {
      void file
      return api.call('esd/code/words', { view: view.view })
    },
    { outdated: (event) => event.kind === 'locale-changed' },
  )
  let editor = $state<ReturnType<typeof ScriptWindow>>()

  async function apply(edit: ScriptEdit) {
    const done = await api.call('esd/code/apply', { view: view.view, ...edit })
    if (done.has_new_comments) run(api.startTask('esd/code/write-comments', { file: edit.file }).done)
    return done
  }

  // ---- What is selected ----

  /** What the script and the other panels point at: `3/m1/5`. */
  let followed: string | undefined
  /** What the other panels said last. */
  let told: string | undefined
  const keyOf = ({ machine, state }: Place) => `${text?.file}/${machine}/${state ?? ''}`

  /** A place that the file has. A state that is only in the script is none. */
  function known(place: Place | undefined): Place | undefined {
    const machine = text?.machines.find(({ name }) => name === place?.machine)
    if (!machine) return undefined
    const state = machine.states.some(([, id]) => id === place!.state) ? place!.state : null
    return { machine: machine.name, state }
  }

  /** The other panels show what the caret is in. */
  function selectAt({ line, by, focused, doc }: CaretLine) {
    if (!text || !focused || by === 'link' || by === 'goto' || by === 'text') return
    const place = known(placeAt(doc, line))
    if (!place || keyOf(place) === followed) return
    followed = keyOf(place)
    run(api.call('esd/code/select', { view: view.view, file: text.file, ...place }))
  }

  const target = $derived.by((): Place | undefined => {
    const machine = text?.machines.find(({ id }) => id === panel?.machine)
    return machine && { machine: machine.name, state: panel?.block?.state ?? null }
  })
  $effect(() => {
    if (!text || !editor || !target || panel?.file?.file !== text.file) return
    const key = keyOf(target)
    if (key === told) return
    const machine = text.machines.find(({ name }) => name === target.machine)
    // It can be new, or in the file that comes next
    const line =
      target.state === null ? machine?.line : machine?.states.find(([, state]) => state === target.state)?.[0]
    if (line === undefined) return
    told = key
    if (key === followed) return
    followed = key
    editor.show(line, text.file)
  })

  // ---- Links, suggestions and explanations ----

  /** What a word leads to: a machine by its name, or the state of a `goto`. */
  function targetOf({ kind, text, from, doc }: Word): Place | undefined {
    if (kind === 'function') return isMachine(text) ? { machine: text, state: null } : undefined
    const state = kind === 'number' ? gotoAt(doc.line(from.line), from.column, text) : undefined
    const machine = state === undefined ? undefined : placeAt(doc, from.line)?.machine
    return state === undefined || machine === undefined ? undefined : { machine, state }
  }
  const link = {
    test: (word: Word) => targetOf(word) !== undefined,
    open(word: Word) {
      const to = targetOf(word)
      if (!to) return
      const line = lineOf(word.doc, to)
      if (line !== undefined) editor?.goTo(line)
      if (known(to)) followed = keyOf(to)
      run(api.call('esd/code/follow', { view: view.view, ...to }))
    },
  }

  const suggestions = $derived([
    ...(words.value?.commands ?? []).map(({ name, signature }): CompletionItem => ({
      label: name,
      kind: 'method',
      detail: signature,
    })),
    ...(words.value?.functions ?? []).map(({ name, signature }): CompletionItem => ({
      label: name,
      kind: 'function',
      detail: signature,
    })),
    ...(text?.machines ?? []).map(({ name, alias }): CompletionItem => ({
      label: name,
      kind: 'function',
      detail: alias ?? undefined,
    })),
  ])
  const complete = ({ inString, inComment }: CompletionContext) => (inString || inComment ? [] : suggestions)

  async function hover({ isWord, from, to, doc }: Word) {
    if (!isWord || !text) return null
    const place = { line: doc.line(from.line), start: from.column, end: to.column }
    return api.call('esd/code/hover', { file: text.file, ...place })
  }
</script>

{#if answer.error && !text}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.file}
  <EmptyState title={t('ESD_Code_No_File')} />
{:else if panel?.file && panel.file.problem !== null}
  <EmptyState title={t('ESD_MachineList_Not_Loaded')} text={panel.file.problem} />
{:else if text}
  <ScriptWindow
    bind:this={editor}
    texts="ESD"
    script={text}
    count={t('ESD_Code_Machines', text.machines.length)}
    {language}
    {apply}
    {complete}
    {hover}
    {link}
    oncaretline={selectAt}
  />
{:else}
  <Progress value={null} label={panel?.file?.name ?? t('ESD_Window_Code')} />
{/if}
