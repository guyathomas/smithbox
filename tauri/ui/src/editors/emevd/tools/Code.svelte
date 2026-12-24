<!-- The Code window: the file of the view as a script (`EmevdCodeView.cs`). What is typed is applied when the editor is left. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import type { CaretLine, CompletionContext, CompletionItem, Word } from '$lib/code-editor'
  import { EmptyState, ErrorPanel, Progress, t } from '$lib/kit'
  import { ScriptWindow, type ScriptEdit } from '$lib/script-window'
  import { run, scriptOutdated, useEmevd } from '../ui/shared.svelte'
  import { argumentAt, emevd as language, eventAt } from './language'

  const emevd = useEmevd()
  const { api, view } = emevd
  const panel = $derived(emevd.panel)
  const answer = resource(() => api.call('emevd/code/text', { view: view.view }), {
    outdated: scriptOutdated(api.id, () => view.view),
  })
  const words = resource(() => api.call('emevd/code/words'), { outdated: (event) => event.kind === 'locale-changed' })
  /** Null while the file is read. */
  const text = $derived(answer.value)

  let editor = $state<ReturnType<typeof ScriptWindow>>()

  async function apply(edit: ScriptEdit) {
    const done = await api.call('emevd/code/apply', { view: view.view, ...edit })
    if (done.has_new_comments) run(api.startTask('emevd/code/write-comments').done)
    return done
  }

  // ---- What is selected ----

  /** What the script and the other panels point at. */
  let followed: number | undefined
  /** What the other panels said last. */
  let told: number | undefined

  /** The other panels show what the caret is in. */
  function selectAt({ line, by, focused, pending, doc }: CaretLine) {
    if (!text || !focused || by === 'link' || by === 'goto' || by === 'text') return
    const block = pending
      ? text.events.find((event) => event.id === eventAt(doc, line))?.event
      : text.blocks.findLast(([at]) => at <= line)?.[1]
    if (block === undefined || block === followed) return
    followed = block
    run(api.call('emevd/code/select', { view: view.view, block }))
  }

  const target = $derived(panel?.active ?? panel?.event ?? undefined)
  $effect(() => {
    if (!text || !editor || target === undefined || target === told) return
    // It can be new, or in the file that comes next
    const line = text.blocks.find(([, block]) => block === target)?.[0]
    if (line === undefined) return
    told = target
    if (target === followed) return
    followed = target
    editor.show(line, text.file)
  })

  // ---- Links, suggestions and explanations ----

  /** The argument with the event that an instruction starts, by what it is called in a script. */
  const calls = $derived(
    new Map(
      (words.value?.instructions ?? []).flatMap(({ name, key, call }) =>
        call === null ? [] : [key, ...(name === null ? [] : [name])].map((name) => [name, call] as const),
      ),
    ),
  )
  const link = {
    test({ kind, text, from, doc }: Word) {
      if (kind !== 'number' || !/^[0-9]+$/.test(text)) return false
      const at = argumentAt(doc.line(from.line), from.column)
      return at !== undefined && calls.get(at.name) === at.index
    },
    open(word: Word) {
      if (text) run(api.call('emevd/code/follow', { view: view.view, file: text.file, id: Number(word.text) }))
    },
  }

  const suggestions = $derived([
    ...(words.value?.instructions ?? []).flatMap(({ name, signature }): CompletionItem[] =>
      name === null ? [] : [{ label: name, kind: 'method', detail: signature }],
    ),
    ...(words.value?.values ?? []).map(({ name, list }): CompletionItem => ({
      label: name,
      kind: 'constant',
      detail: list,
    })),
  ])
  const complete = ({ inString, inComment }: CompletionContext) => (inString || inComment ? [] : suggestions)

  async function hover({ isWord, from, to, doc }: Word) {
    if (!isWord || !text) return null
    return api.call('emevd/code/hover', {
      file: text.file,
      line: doc.line(from.line),
      start: from.column,
      end: to.column,
      event: eventAt(doc, from.line) ?? null,
    })
  }
</script>

{#if answer.error && !text}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.file}
  <EmptyState title={t('EMEVD_Code_No_File')} />
{:else if panel?.file && panel.file.problem !== null}
  <EmptyState title={t('EMEVD_EventList_Not_Loaded')} text={panel.file.problem} />
{:else if text}
  <ScriptWindow
    bind:this={editor}
    texts="EMEVD"
    script={text}
    count={t('EMEVD_Code_Events', text.events.length)}
    {language}
    {apply}
    {complete}
    {hover}
    {link}
    oncaretline={selectAt}
  />
{:else}
  <Progress value={null} label={panel?.file?.name ?? t('EMEVD_Window_Code')} />
{/if}
