<!-- Merges what another project, a mod or a file has into this project (`TextMerge.cs` and the merges of the other editors).
     An analysis makes a plan, which stays in Rust; the user goes through it and applies it as one step of undo. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { resource, useProject, type Task, type TaskOptions } from '$lib/api'
  import { Button, ErrorPanel, Progress, Section, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MergeConflicts, MergeFrom, MergeState } from '../../bindings/ed-text/tools'
  import Changes from './Changes.svelte'
  import Choice from './Choice.svelte'
  import Source from './Source.svelte'
  import type { FolderSetting } from './folder'
  import type { MergeForm } from './state.svelte'
  import ExtraFiles from './ExtraFiles.svelte'
  import type { MergeEditor, SourceKind } from './types'

  interface Props<Merged> {
    editor: MergeEditor
    form: MergeForm
    hint: string
    /** The two settings that every merge has, as they are saved. */
    source: number
    conflicts: number
    onsource: (source: number) => void
    onconflicts: (conflicts: number) => void
    extensions: string[]
    sourcePrefix?: string
    folder?: FolderSetting
    sources?: SourceKind[]
    /** Options that only this editor has. */
    options?: Snippet<[MergeFrom['kind']]>
    analyse: (from: MergeFrom, conflicts: MergeConflicts, options: TaskOptions) => Task<null>
    /** Applies it and gives what to say. */
    apply: (run: number) => Promise<Merged>
    onapplied?: (merged: Merged) => void
    /** Between the buttons and the plan. */
    children?: Snippet
  }

  let {
    editor,
    form,
    hint,
    source,
    conflicts,
    onsource,
    onconflicts,
    extensions,
    sourcePrefix,
    folder,
    sources = ['Project', 'Folder', 'File'],
    options,
    analyse,
    apply,
    onapplied,
    children,
  }: Props<{ messages: string[] }> = $props()

  const api = useProject()
  const view = useView()
  const modes = ['KeepMine', 'TakeTheirs', 'AskEach'] as const
  const kind = $derived(sources[source] ?? sources[0] ?? 'Project')
  const mode = $derived(modes[conflicts] ?? 'KeepMine')
  const job = $derived(form.analysing)

  const answer = resource(
    () => {
      void [job.round, form.round]
      return api.call(`${editor}/merge/state`, { view: view.view })
    },
    { outdated: ({ kind }) => kind === 'settings-changed' || kind === 'locale-changed' },
  )
  const plan: (MergeState & { extras?: string[] }) | null | undefined = $derived(answer.value)
  let failure = $state.raw<unknown>()

  const from = $derived.by((): MergeFrom | undefined => {
    if (kind === 'Project') return form.project ? { kind, guid: form.project } : undefined
    if (kind === 'Transfer') return form.transfer ? { kind: 'File', path: form.transfer } : undefined
    const path = kind === 'Folder' ? form.folder : form.file
    return path ? { kind, path } : undefined
  })

  async function act(what: () => Promise<unknown>) {
    const origin = form
    failure = undefined
    try {
      await what()
    } catch (reason) {
      if (origin === form) failure = reason
    }
    origin.round++
  }
  export function clear() {
    // An analysis of what isn't chosen any more
    job.cancel()
    form.messages = []
    void act(() => api.call(`${editor}/merge/clear`, { view: view.view }))
  }
  function start() {
    if (!from) return
    const wanted = $state.snapshot(from)
    failure = undefined
    form.messages = []
    form.group = undefined
    void job.run((options) => analyse(wanted, mode, options))
  }
  let applying = $state(false)
  async function accept(run: number) {
    const origin = form
    applying = true
    await act(async () => {
      const merged = await apply(run)
      origin.messages = merged.messages
      if (origin === form) onapplied?.(merged)
    })
    applying = false
  }
</script>

<div class="tool">
  <p class="hint">{hint}</p>
  <Source
    {form}
    {kind}
    {extensions}
    {sources}
    prefix={sourcePrefix}
    {folder}
    place="{editor}-merge"
    onkind={(next) => {
      onsource(sources.indexOf(next))
      clear()
    }}
    onchanged={clear}
  />
  <Section
    title={t('TEXT_TextMerge_Header_Options')}
    tip={t(editor === 'text' ? 'TEXT_TextMerge_Header_Options_TT' : 'MERGE_Header_Options_TT')}
  >
    {@render options?.(kind === 'Transfer' ? 'File' : kind)}
    <p>{t('TEXT_TextMerge_Conflict_Label')}</p>
    <Choice
      label={t('TEXT_TextMerge_Conflict_Label')}
      value={mode}
      options={modes.map((value) => {
        const key =
          sourcePrefix === 'MAT_Merge'
            ? `MAT_Merge_Conflict_Mode_${value === 'AskEach' ? 'Skip' : value}`
            : `TEXT_TextMerge_Conflict_${value.replace(/(?<=.)[A-Z]/, '_$&')}`
        const help = editor === 'text' || value === 'AskEach' ? key : key.replace(/^TEXT_TextMerge_/, 'MERGE_')
        return { value, label: t(key), tip: t(`${help}_TT`) }
      })}
      onselect={(next) => {
        if (next === mode) return
        onconflicts(modes.indexOf(next))
        clear()
      }}
    />
  </Section>
  <div class="buttons">
    <Button
      primary={!plan}
      tip={t('TEXT_TextMerge_Action_Analyse_TT')}
      disabled={job.running || applying || (!from && t('MERGE_No_Source'))}
      onclick={start}
    >
      {t('TEXT_TextMerge_Action_Analyse')}
    </Button>
    <Button
      primary={!!plan}
      tip={t('TEXT_TextMerge_Action_Apply_TT')}
      disabled={job.running || applying || !plan?.groups.length || (plan.unresolved > 0 && t('MERGE_Unresolved_First'))}
      onclick={() => plan && accept(plan.run)}
    >
      {t('TEXT_TextMerge_Action_Apply')}
    </Button>
    <Button tip={t('TEXT_TextMerge_Action_Clear_TT')} disabled={applying || !plan} onclick={clear}>
      {t('TEXT_TextMerge_Action_Clear')}
    </Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('TEXT_TextMerge_Analysing')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if applying}<Progress value={null} label={t('MERGE_Applying')} />{/if}
  {#if failure ?? job.error ?? answer.error}<ErrorPanel error={failure ?? job.error ?? answer.error} compact />{/if}
  {#if form.messages.length}
    <div role="status">
      {#each form.messages as message, at (at)}<p>{message}</p>{/each}
    </div>
  {/if}
  {@render children?.()}
  {#if plan && !job.running}
    {#if plan.unresolved}<p class="open">
        {t(editor === 'text' ? 'TEXT_TextMerge_Unresolved_Hint' : 'MERGE_Unresolved_Hint', plan.unresolved)}
      </p>{/if}
    {#if editor !== 'text' && plan.extras?.length}
      {#key plan.run}
        <ExtraFiles {editor} {form} run={plan.run} files={plan.extras} {act} />
      {/key}
    {/if}
    <Changes {editor} {form} {plan} {act} />
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .hint {
    color: var(--kit-muted);
    white-space: pre-line;
  }

  .open {
    color: var(--kit-warning);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
