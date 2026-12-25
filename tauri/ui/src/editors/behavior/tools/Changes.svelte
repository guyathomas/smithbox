<!-- What the file adds, removes and changes compared with the game's (`HavokBehaviorChangesTool.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import {
    IconButton,
    ErrorPanel,
    Progress,
    SearchField,
    Section,
    Select,
    t,
    tooltip,
    Tree,
    VanillaMark,
  } from '$lib/kit'
  import { run, useBehavior, useComparison } from '../ui/shared.svelte'
  import Page from './Page.svelte'
  import { formsOf, type ChangesFilter } from './state.svelte'

  const behavior = useBehavior()
  const { api, of, options, info: shown, havok } = behavior
  const form = formsOf(api.id, of.view).changes
  useComparison(behavior)

  const answer = resource(
    () => {
      void options.changes.round
      return api.call('behavior/changes', of)
    },
    {
      outdated: (event) =>
        havok.isMine(event) ||
        (event.kind === 'doc-changed' && event.project === api.id && event.docs.includes(shown.value?.doc ?? -1)),
    },
  )
  const info = $derived(answer.value)
  const isCompared = $derived(info?.state === 'Compared' || info?.state === 'Outdated')
  const isOutdated = $derived(info?.state === 'Outdated')

  const TEXTS = {
    Unknown: 'HAVOK_Changes_Reading_Game',
    New: 'HAVOK_Changes_Not_In_Game',
    Unchanged: 'HAVOK_Changes_None_Found',
    Unavailable: 'HAVOK_Changes_Unavailable',
  } as const
  const filters = ['All', 'Events', 'Variables', 'Objects'] as const

  const revert = (row: number) =>
    info && run(api.call('behavior/changes/revert', { ...of, row, version: info.version }))
  const toggle = ({ id }: ListRow, open: boolean) =>
    void (form.open = open ? [...form.open, id] : form.open.filter((other) => other !== id))
</script>

{#snippet line({ id, cells, depth, vanilla }: ListRow)}
  {#if depth}
    {const [path = '', before = '', after = '', how] = $derived(cells)}
    <span class="row">
      <span class="kit-cut" {@attach tooltip({ text: `${path}\n${before} → ${after}`, wide: true })}>
        <span class="path">{path}</span>
        {before} → {after}
      </span>
      {#if how === 'Structure'}
        <span class="end hint" {@attach tooltip({ text: t('HAVOK_Changes_Structural_TT'), wide: true })}>
          {t('HAVOK_Changes_Structural')}
        </span>
      {:else if how}
        <span class="end">
          <IconButton
            plain
            icon="Undo"
            label={t('HAVOK_Changes_Revert')}
            tip={t('HAVOK_Changes_Revert_TT')}
            disabled={isOutdated || (how === 'Missing' ? t('HAVOK_Changes_Revert_Missing_TT') : false)}
            onclick={() => revert(id)}
          />
        </span>
      {/if}
    </span>
  {:else if cells.length}
    {const [status, type = '', name = '', fields = '0', canRevert] = $derived(cells)}
    <span class="row">
      <span
        class="kit-cut"
        {@attach tooltip({
          text: [`${type} ${name}`, t(status === 'Removed' ? 'HAVOK_Changes_Removed_TT' : 'HAVOK_Changes_Row_TT')].join(
            '\n\n',
          ),
          wide: true,
        })}
      >
        <VanillaMark status={vanilla}>{t(`HAVOK_Changes_Status_${status}`)}</VanillaMark>
        <!-- In a narrow panel the end is cut off -->
        {name}
        <span class="hint">{type}</span>
      </span>
      {#if fields !== '0'}<span class="hint fields">{t('HAVOK_Changes_Field_Count', Number(fields))}</span>{/if}
      {#if canRevert}
        <span class="end">
          <IconButton
            plain
            icon="Undo"
            label={t('HAVOK_Changes_Revert_Values')}
            tip={t('HAVOK_Changes_Revert_Values_TT')}
            disabled={isOutdated}
            onclick={() => revert(id)}
          />
        </span>
      {/if}
    </span>
  {/if}
{/snippet}

<Page hint={t('HAVOK_Changes_Hint')}>
  {#if options.changes.error ?? answer.error}
    <ErrorPanel error={options.changes.error ?? answer.error} compact />
  {/if}
  {#if options.changes.running && !isCompared}
    <Progress
      value={options.changes.info?.progress ?? null}
      label={t('HAVOK_Changes_Header')}
      message={options.changes.info?.message}
    />
  {/if}
  <Section title={t('HAVOK_Tool_Results_Header')} tip={t('HAVOK_Changes_Results_Header_TT')} fill={isCompared}>
    {#if info === null}
      <p class="hint">{t('HAVOK_Scope_Needs_File')}</p>
    {:else if info && info.state !== 'Compared' && info.state !== 'Outdated'}
      <p role="status">{t(TEXTS[info.state])}</p>
    {:else if info}
      <p role="status">
        {t('HAVOK_Changes_Summary', info.added, info.removed, info.modified)}
        {#if isOutdated}<span class="hint">{t('HAVOK_Changes_Updating')}</span>{/if}
      </p>
      <div class="line">
        <Select
          value={form.filter}
          options={filters.map((filter) => ({ value: filter, label: t(`HAVOK_Changes_Filter_${filter}`) }))}
          label={t('HAVOK_Changes_Filter')}
          onselect={(filter) => void (form.filter = filter as ChangesFilter)}
        />
      </div>
      <SearchField
        value={form.text}
        exact={false}
        placeholder={t('HAVOK_Changes_Filter_Hint')}
        onfilter={(text) => void (form.text = text)}
      />
      <div class="list">
        <Tree
          source="behavior/changes/rows"
          args={{
            ...of,
            filter: form.filter,
            text: form.text,
            open: form.open,
            version: info.version,
            state: info.state,
          }}
          label={t('HAVOK_Tool_Results_Header')}
          row={line}
          multiple={false}
          ontoggle={toggle}
        />
      </div>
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
  }

  .path {
    color: var(--ImGui_AliasName_Text);
  }

  .fields,
  .end {
    flex: none;
    white-space: nowrap;
  }

  .end {
    margin-inline-start: auto;
  }
</style>
