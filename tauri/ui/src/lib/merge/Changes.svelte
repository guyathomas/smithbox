<!-- The plan: its files, and the changes in one of them with a tick or a choice for each. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { Button, Checkbox, Rows, Section, Select, TextField, t, tooltip, VirtualList } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MergeChoice, MergeGroup, MergeState } from '../../bindings/ed-text/tools'
  import FileDetails from './FileDetails.svelte'
  import Choice from './Choice.svelte'
  import type { MergeForm } from './state.svelte'
  import type { MergeEditor, MergeFilter } from './types'

  interface Props {
    editor: MergeEditor
    form: MergeForm
    plan: MergeState
    /** Runs a command and asks for the plan again. */
    act: (what: () => Promise<unknown>) => Promise<void>
  }

  let { editor, form, plan, act }: Props = $props()
  const prefix = $derived(editor === 'text' ? 'TEXT_TextMerge' : 'MERGE')

  const api = useProject()
  const view = useView()
  const filters: Record<MergeFilter, string> = {
    All: 'TEXT_TextMerge_Filter_All',
    Added: 'TEXT_TextMerge_Kind_Add',
    Changed: 'TEXT_TextMerge_Kind_Change',
    Conflicts: 'TEXT_TextMerge_Kind_Conflict',
    Unresolved: 'TEXT_TextMerge_Filter_Unresolved',
    Removed: 'TEXT_TextMerge_Kind_Removed',
  }
  const kinds: Record<string, string> = {
    Added: 'TEXT_TextMerge_Kind_Add',
    Changed: 'TEXT_TextMerge_Kind_Change',
    Conflict: 'TEXT_TextMerge_Kind_Conflict',
    Removed: 'TEXT_TextMerge_Kind_Removed',
  }

  const count = ({ counts }: MergeGroup) =>
    ({
      All: 1,
      Added: counts.added,
      Changed: counts.changed,
      Conflicts: counts.conflicts,
      Unresolved: counts.unresolved,
      Removed: counts.removed,
    })[form.filter]
  let search = $state('')
  const matching = $derived(
    plan.groups.filter(({ label }) => label.toLocaleLowerCase().includes(search.toLocaleLowerCase())),
  )
  const groups = $derived(matching.filter((group) => count(group) > 0))
  // It stays when the last open conflict of it was decided
  const shown = $derived(matching.find(({ id }) => id === form.group) ?? groups[0])
  const conflicts = $derived(plan.groups.some(({ counts }) => counts.conflicts > 0))

  const choose = (items: number[] | null, choice: MergeChoice) =>
    act(() => api.call(`${editor}/merge/choose`, { view: view.view, run: plan.run, items, choice }))
  function renumber(value: string, item: number) {
    if (editor === 'text') return
    const task = `${editor}/merge/new-id` as const
    return act(() => api.call(task, { view: view.view, run: plan.run, item, value }))
  }
  const include = (group: number, included: boolean) =>
    act(() => api.call(`${editor}/merge/include`, { view: view.view, run: plan.run, group, included }))
  const versions = (row: ListRow) => t('TEXT_TextMerge_Row_Versions_TT', ...row.cells.slice(4, 7))
  const sides = $derived(
    (['Mine', 'Theirs'] as const).map((value) => ({
      value,
      label: t(`TEXT_TextMerge_Choice_${value}`),
      tip: t(`${prefix}_Choice_${value}_TT`),
    })),
  )
</script>

{#snippet line(row: ListRow)}
  {const [kind, choice, name] = $derived(row.cells)}
  <span class="use">
    {#if kind === 'Conflict'}
      <Choice
        label={name ?? ''}
        value={choice === 'Unresolved' || row.cells[7] ? undefined : (choice as MergeChoice)}
        options={sides}
        onselect={(side) => void choose([row.id], side)}
      />
    {:else if kind}
      <Checkbox
        checked={choice === 'Theirs'}
        target={row.id}
        onchange={(on, item) => choose([item], on ? 'Theirs' : 'Mine')}
        label={name}
        tip={t('TEXT_TextMerge_Row_Include_TT')}
      />
    {/if}
  </span>
  <span
    class={['name kit-cut', { path: editor !== 'text' }]}
    {@attach tooltip(name ?? t('TEXT_TextMerge_Row_Jump_TT'))}
  >
    {name}
  </span>
  {#if row.cells[7] !== undefined}
    <span class="renumber" {@attach tooltip(t('MERGE_Renumber_TT'))}>
      <TextField
        value={row.cells[7]}
        target={row.id}
        label={t('MERGE_Renumber')}
        placeholder={t('MERGE_Renumber')}
        oncommit={renumber}
      />
    </span>
  {/if}
  <span class="kind kit-cut">{kind ? t(kinds[kind] ?? kind) : ''}</span>
  <span class="text kit-cut" dir="auto" {@attach tooltip({ text: versions(row), wide: true })}>{row.cells[3]}</span>
{/snippet}

<Section title={t('TEXT_TextMerge_Header_Plan')} tip={t(`${prefix}_Header_Plan_TT`)} fill={plan.groups.length > 0}>
  <p role="status">{plan.summary}</p>
  {#each plan.notices as { text, details }, i (i)}
    <p class="notice"><span {@attach tooltip(details ? { text: details, wide: true } : undefined)}>{text}</span></p>
  {/each}
  {#if plan.groups.length}
    <div class="bar">
      {#if conflicts}
        <Button tip={t(`${prefix}_Action_Keep_All_Mine_TT`)} onclick={() => choose(null, 'Mine')}>
          {t('TEXT_TextMerge_Action_Keep_All_Mine')}
        </Button>
        <Button tip={t(`${prefix}_Action_Take_All_Theirs_TT`)} onclick={() => choose(null, 'Theirs')}>
          {t('TEXT_TextMerge_Action_Take_All_Theirs')}
        </Button>
      {/if}
      <Select
        value={form.filter}
        options={Object.entries(filters).map(([value, key]) => ({ value, label: t(key) }))}
        onselect={(value) => void (form.filter = value as MergeFilter)}
        label={t('TEXT_TextMerge_Filter_TT')}
        tip={t('TEXT_TextMerge_Filter_TT')}
      />
    </div>
    {#if editor === 'material' || plan.groups.length > 8}
      <input
        class="kit-input"
        type="search"
        bind:value={search}
        aria-label={t('MERGE_Filter_Name')}
        placeholder={t('MERGE_Filter_Name')}
      />
    {/if}
    <div class="groups" style:height="{Math.min(5, groups.length) * 1.9}rem">
      <Rows count={groups.length} role="list" rowHeight={1.9} style="height: 100%" key={(index) => groups[index]!.id}>
        {#snippet row(index: number)}
          {const { id, label, included } = $derived(groups[index]!)}
          <div role="listitem" class={['group', { shown: id === shown?.id }]}>
            <Checkbox
              checked={included}
              target={id}
              onchange={(on, group) => include(group, on)}
              {label}
              tip={t(`${prefix}_Group_Include_TT`)}
            />
            <button type="button" aria-pressed={id === shown?.id} onclick={() => void (form.group = id)}>
              {label}
            </button>
          </div>
        {/snippet}
      </Rows>
    </div>
    {#if shown}
      {#if editor === 'material' || editor === 'esd' || editor === 'fx'}
        {#key [plan.run, shown.id].join('/')}
          <FileDetails {editor} {form} run={plan.run} group={shown.id} {act} />
        {/key}
      {/if}
      <div class="head" aria-hidden="true">
        <span class="use">{t('TEXT_TextMerge_Column_Use')}</span>
        <span class={['name', { path: editor !== 'text' }]}>
          {t(editor === 'text' ? 'TEXT_TextMerge_Column_ID' : 'MERGE_Item')}
        </span>
        <span class="kind">{t('TEXT_TextMerge_Column_Kind')}</span>
        <span class="text">{t(editor === 'text' ? 'TEXT_TextMerge_Column_Text' : 'MERGE_Details')}</span>
      </div>
      <div class="rows">
        <!-- In a narrow column the conflict choices occupy two lines. Measure the row so the next one stays clear. -->
        <VirtualList
          source="{editor}/merge"
          args={{ view: view.view, run: plan.run, group: shown.id, filter: form.filter, round: form.round }}
          label={shown.label}
          row={line}
          wrap
          multiple={false}
          outdated={(event) =>
            event.kind === 'settings-changed' ||
            event.kind === 'locale-changed' ||
            (event.kind === 'view-changed' &&
              event.project === api.id &&
              event.editor === editor &&
              event.view === view.view &&
              event.change !== 'Closed')
              ? 'rows'
              : undefined}
        >
          {#snippet empty()}<p>{t('MERGE_No_Items')}</p>{/snippet}
        </VirtualList>
      </div>
    {/if}
  {:else}
    <p>{t(`${prefix}_Plan_Empty`)}</p>
  {/if}
</Section>

<style>
  p {
    margin: 0;
  }

  .notice {
    color: var(--kit-warning);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }

  .groups {
    max-height: 10rem;
    margin: 0;
    padding: 0;
    min-height: 0;
    border: 1px solid var(--kit-line);
  }

  .group {
    height: 100%;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0 0.3rem;
  }

  .shown {
    background: var(--kit-selected);
  }

  .group button {
    flex: 1;
    min-width: 0;
    padding: 0.15rem 0;
    overflow: hidden;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .head {
    display: flex;
    gap: 0.4rem;
    padding: 0 0.4rem;
    color: var(--kit-muted);
  }

  .use {
    flex: 0 0 8.5rem;
  }

  .name {
    flex: 0 0 5rem;
  }

  .path {
    flex: 2;
    min-width: 5rem;
  }

  .renumber {
    display: flex;
    flex: 0 1 7rem;
    min-width: 4rem;
  }

  .kind {
    flex: 0 0 5rem;
  }

  .text {
    flex: 1;
    min-width: 0;
  }

  .rows {
    display: flex;
    flex: 1 0 14rem;
    flex-direction: column;
    min-height: 0;
  }
</style>
