<!-- What Search and Problems have in common: the files to go through, a button and what was found. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import { ErrorPanel, Progress, Section, t, tooltip, VirtualList } from '$lib/kit'
  import type { BehaviorScanInfo, ScanScope } from '../../../bindings/ed-havok/behavior_tools'
  import type { Behavior } from '../ui/shared.svelte'
  import Choice from './Choice.svelte'
  import Page from './Page.svelte'
  import type { ScanForm } from './state.svelte'

  interface Props {
    behavior: Behavior
    form: ScanForm
    /** Before the names of its texts: `HAVOK_SearchTool`. */
    texts: string
    /** Of a row, which gets its text and what its object is. */
    tip: (text: string, object: string) => string
    notRun: string
    /** Before the scope. */
    children?: Snippet
    /** Gets why the tool can't run. */
    buttons: Snippet<[string | false, BehaviorScanInfo | undefined]>
    /** How much was found. */
    summary: Snippet<[BehaviorScanInfo]>
  }

  let { behavior, form, texts, tip, notRun, children, buttons, summary }: Props = $props()
  const { api, of, info } = untrack(() => behavior)
  const { job } = $derived(form)

  const answer = resource(
    () => {
      // It has the results of a run that isn't over, too
      void [job.round, job.info]
      return api.call('behavior/scan', { ...of, tool: form.tool })
    },
    {
      outdated: (event, value) =>
        event.kind === 'doc-changed' && event.project === api.id && !!value?.doc && event.docs.includes(value.doc),
    },
  )
  // What was found in other files says nothing about these
  const scan = $derived(answer.value?.scope === form.scope ? answer.value : undefined)

  const scopes = ['File', 'Binder', 'Modified', 'All'] as const satisfies readonly ScanScope[]
  const needsFile = $derived(
    (form.scope === 'File' || form.scope === 'Binder') && info.value === null ? t('HAVOK_Scope_Needs_File') : false,
  )
</script>

{#snippet line({ cells }: ListRow)}
  {const [file = '', text = '', object = ''] = $derived(cells)}
  <span class="row" {@attach tooltip({ text: tip(text, object), wide: true })}>
    {#if form.scope !== 'File'}<span class="file">{file}</span>{/if}
    <span class="kit-cut">{text}</span>
  </span>
{/snippet}

<Page hint={t(`${texts}_Hint`)}>
  {@render children?.()}
  <Section title={t('HAVOK_Tool_Scope_Header')} tip={t('HAVOK_Tool_Scope_Header_TT')}>
    <Choice
      value={form.scope}
      options={scopes.map((scope) => ({
        value: scope,
        label: t(`HAVOK_Scope_${scope}`),
        tip: t(`HAVOK_Scope_${scope}_TT`),
      }))}
      label={t('HAVOK_Tool_Scope_Header')}
      onselect={(scope) => void (form.scope = scope)}
    />
    {#if needsFile}<p class="hint">{needsFile}</p>{/if}
  </Section>
  <div class="buttons">{@render buttons(needsFile, scan)}</div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t(`${texts}_Header`)}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
  <Section title={t('HAVOK_Tool_Results_Header')} tip={t(`${texts}_Results_Header_TT`)} fill={!!scan?.count}>
    {#if scan && scan.state !== 'New'}
      <div role="status">
        {#if scan.state !== 'Running' || scan.count}{@render summary(scan)}{/if}
        {#each scan.notes as note (note)}
          <p
            class="warning"
            {@attach tooltip(scan.failed.length ? { text: scan.failed.join('\n'), wide: true } : undefined)}
          >
            {note}
          </p>
        {/each}
      </div>
      {#if scan.count}
        <div class="list">
          <VirtualList
            source="behavior/scan/results"
            args={{ ...of, tool: form.tool, run: scan.run, count: scan.count }}
            label={t('HAVOK_Tool_Results_Header')}
            row={line}
            multiple={false}
          />
        </div>
      {/if}
    {:else if answer.value && !job.running}
      <p class="hint">{notRun}</p>
    {/if}
  </Section>
</Page>

<style>
  .row {
    display: flex;
    flex: 1;
    gap: 0.5rem;
    align-items: center;
    min-width: 0;
    height: 100%;
    white-space: pre;
  }

  .file {
    flex: none;
    color: var(--kit-muted);
  }
</style>
