<!-- The Code window: the file of the view as a script (`EmevdCodeView.cs`). What is typed is applied when the editor is left. -->
<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import {
    CodeEditor,
    type CaretLine,
    type CodeEdit,
    type CodeMarker,
    type CommitResult,
    type CompletionContext,
    type CompletionItem,
    type EditStatus,
    type Refusal,
    type Word,
  } from '$lib/code-editor'
  import { EmptyState, ErrorPanel, HelpButton, Icon, Progress, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import { run, scriptOutdated, useEmevd } from '../ui/shared.svelte'
  import { argumentAt, emevd as language, eventAt } from './language'

  interface Target {
    file: number
    name: string
  }

  const emevd = useEmevd()
  const { api, view } = emevd
  const panel = $derived(emevd.panel)
  const answer = resource(() => api.call('emevd/code/text', { view: view.view }), {
    outdated: scriptOutdated(api.id, () => view.view),
  })
  const words = resource(() => api.call('emevd/code/words'), { outdated: (event) => event.kind === 'locale-changed' })
  /** Null while the file is read. */
  const text = $derived(answer.value)

  let editor = $state<ReturnType<typeof CodeEditor<Target>>>()
  let status = $state.raw<EditStatus>()

  const markers = $derived({
    version: text?.version ?? 0,
    items: (text?.warnings ?? []).map((warning): CodeMarker => ({ ...warning, severity: 'warning' })),
  })
  const refused = $derived(status?.pending ? status.refused : undefined)
  const warning = $derived(refused ? undefined : text?.warnings[0])

  // ---- Applying ----

  async function commit({ target, text, version, follows }: CodeEdit<Target>): Promise<CommitResult> {
    const { file } = target
    const done = await api.call('emevd/code/apply', { view: view.view, file, text, version, follows })
    if (done.problem) {
      const { line, column, message } = done.problem
      return { state: 'refused', message, at: { line, column } }
    }
    if (done.has_new_comments) run(api.startTask('emevd/code/write-comments').done)
    return { state: done.state === 'Applied' ? 'applied' : 'unchanged', version: done.version }
  }

  function discarded({ target }: CodeEdit<Target>, refused?: Refusal) {
    const { message, at } = refused ?? { message: t('CODE_Not_Applied') }
    const told = at ? t('EMEVD_Code_Discarded', target.name, at.line + 1, message) : message
    report(new ApiError({ code: 'Invalid', message: told, details: null }))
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
    editor.goTo(line, { key: String(text.file), unlessFocused: true })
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
  <div class="panel">
    <div class="head">
      <span>{text.name}</span>
      <span class="muted">{t('EMEVD_Code_Events', text.events.length)}</span>
      <HelpButton title={t('EMEVD_Window_Code')} texts={[t('EMEVD_Code_Help_TT')]} />
      {#if status?.pending}
        <span class="pending" {@attach tooltip(t('EMEVD_Code_Not_Applied_TT'))}>{t('EMEVD_Code_Not_Applied')}</span>
      {/if}
    </div>
    {#if text.inexact !== null}
      {const why = $derived(t('EMEVD_Code_Inexact_TT', text.inexact))}
      <p class="warning" role="status" {@attach tooltip({ text: why, wide: true })}>
        <Icon name="ExclamationTriangle" />
        {t('EMEVD_Code_Inexact')}
      </p>
    {/if}
    {#if refused}
      {const { message, at } = $derived(refused)}
      <p class="problem" role="alert" {@attach tooltip({ text: t('EMEVD_Code_Problem_TT'), wide: true })}>
        {#if at}
          <button type="button" onclick={() => editor?.goTo(at.line, { column: at.column, focus: true })}>
            {t('EMEVD_Code_Problem', at.line + 1, at.column + 1, message)}
          </button>
        {:else}{message}{/if}
      </p>
    {:else if warning}
      <p class="warning">
        <button type="button" onclick={() => editor?.goTo(warning.line, { focus: true })}>
          {t('EMEVD_Code_Warning', warning.line + 1, warning.message)}
        </button>
      </p>
    {/if}
    <div class="script">
      <CodeEditor
        bind:this={editor}
        doc={{
          key: String(text.file),
          text: text.text,
          version: text.version,
          target: { file: text.file, name: text.name },
        }}
        {language}
        label={t('EMEVD_Window_Code')}
        readonly={text.inexact !== null}
        {markers}
        {complete}
        {hover}
        {link}
        oncommit={commit}
        onstatus={(now) => (status = now)}
        oncaretline={selectAt}
        ondiscard={discarded}
      />
    </div>
  </div>
{:else}
  <Progress value={null} label={panel?.file?.name ?? t('EMEVD_Window_Code')} />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.2rem 0.5rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .pending {
    color: var(--ImGui_ModifiedFilter_Text);
  }

  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }

  p button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  p button:hover {
    text-decoration: underline;
  }

  .script {
    display: flex;
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }
</style>
