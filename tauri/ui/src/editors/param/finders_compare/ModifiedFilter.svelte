<!-- The Modified Filter: rules that mark some of the modified rows in other colours (`ParamModifiedFilter.cs`). -->
<script lang="ts">
  import { resource, useProject, type Event, type ListRow } from '$lib/api'
  import { Alias, Button, Checkbox, confirm, ErrorPanel, Select, t, tooltip, Tree, type Outdated } from '$lib/kit'
  import type { FilterChange, MatchMode } from '../../../bindings/ed-param/finders_compare'
  import FilterRule from './FilterRule.svelte'
  import Section from './Section.svelte'
  import { keptOf } from './state.svelte'

  const api = useProject()
  const kept = keptOf(api)

  const answer = resource(() => api.call('param/filter/panel'), {
    outdated: (event, panel) =>
      event.kind === 'locale-changed' ||
      (event.kind === 'view-changed' && event.project === api.id && event.change === 'Filter') ||
      (event.kind === 'doc-changed' &&
        event.project === api.id &&
        (!panel || event.docs.some((doc) => panel.docs.includes(doc)))),
  })
  const panel = $derived(answer.value)

  let failed = $state.raw<unknown>()

  // Another program may have changed the file since
  api
    .startTask('param/filter/load')
    .done.then(answer.refresh)
    .catch((error: unknown) => (failed = error))

  /** The failure is shown above, also when the field that it is from is gone. */
  async function change(change: FilterChange) {
    failed = undefined
    try {
      await api.startTask('param/filter/change', { change }).done
    } catch (error) {
      failed = error
      throw error
    }
  }
  const run = (what: FilterChange) => void change(what).catch(() => {})

  async function clear() {
    const title = t('PARAM_ModifiedFilter_Clear_Rules')
    const text = t('PARAM_ModifiedFilter_Clear_Rules_Prompt', panel?.rules.length)
    if (await confirm({ title, text, accept: title, danger: true })) run({ kind: 'Clear' })
  }

  const modes: { value: MatchMode; label: string }[] = $derived([
    { value: 'Any', label: t('PARAM_ModifiedFilter_Match_Mode_Any') },
    { value: 'All', label: t('PARAM_ModifiedFilter_Match_Mode_All') },
  ])

  // A change of the rules comes as another `round`. A search in a view is no reason to begin at the top
  function outdated(event: Event, docs: number[]): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'rows'
    if (event.kind !== 'doc-changed' || event.project !== api.id) return undefined
    if (!event.docs.some((doc) => docs.includes(doc))) return undefined
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }
  const toggle = ({ id }: ListRow, open: boolean) =>
    (kept.opened = open ? [...kept.opened, id] : kept.opened.filter((other) => other !== id))
</script>

{#snippet match(row: ListRow)}
  {#if row.open !== null}
    <span class="kit-cut" {@attach tooltip(t('PARAM_ModifiedFilter_Result_Param_TT'))}>{row.cells[0]}</span>
    <Alias text={row.cells[1] ?? ''} mode="cut" />
  {:else}
    <span class={['kit-cut', row.cells.length === 1 && 'more']}>{row.cells[0]}</span>
    <Alias text={row.cells[1] ?? ''} mode="cut" />
  {/if}
{/snippet}

<div class="filter">
  <p class="hint">{t('PARAM_ModifiedFilter_Hint')}</p>
  {#if failed}<ErrorPanel error={failed} compact />{/if}
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if panel?.loaded}
    {#if panel.problem}<ErrorPanel error={panel.problem} compact />{/if}
    <Section title={t('PARAM_ModifiedFilter_Header_Options')}>
      <Checkbox
        checked={panel.enabled}
        onchange={(enabled) => change({ kind: 'Enabled', enabled }).catch(() => {})}
        tip={t('PARAM_ModifiedFilter_Enabled_TT')}
      >
        {t('PARAM_ModifiedFilter_Enabled')}
      </Checkbox>
    </Section>
    <Section title={t('PARAM_ModifiedFilter_Header_Match_Mode')} tip={t('PARAM_ModifiedFilter_Header_Match_Mode_TT')}>
      <Select
        value={panel.mode}
        options={modes}
        onselect={(mode) => change({ kind: 'Mode', mode: mode as MatchMode })}
        label={t('PARAM_ModifiedFilter_Header_Match_Mode')}
        tip={t('PARAM_ModifiedFilter_Match_Mode_TT')}
      />
    </Section>
    <Section title={t('PARAM_ModifiedFilter_Header_Rules')} tip={t('PARAM_ModifiedFilter_Header_Rules_TT')}>
      {#each panel.rules as rule, index (rule.id)}
        <FilterRule
          {rule}
          number={index + 1}
          isLast={index === panel.rules.length - 1}
          isActive={panel.enabled && rule.enabled}
          {change}
        />
      {:else}
        <p>{t('PARAM_ModifiedFilter_No_Rules')}</p>
      {/each}
      <div class="buttons">
        <Button onclick={() => run({ kind: 'Add' })} tip={t('PARAM_ModifiedFilter_Add_Rule_TT')}>
          {t('PARAM_ModifiedFilter_Add_Rule')}
        </Button>
        <Button
          disabled={!panel.rules.length}
          onclick={() => void clear()}
          tip={t('PARAM_ModifiedFilter_Clear_Rules_TT')}
        >
          {t('PARAM_ModifiedFilter_Clear_Rules')}
        </Button>
      </div>
    </Section>
    <Section
      title={t('PARAM_ModifiedFilter_Header_Results')}
      tip={t('PARAM_ModifiedFilter_Header_Results_TT')}
      fill={panel.rows > 0}
    >
      <p role="status">
        {panel.active
          ? t('PARAM_ModifiedFilter_Result_Count', panel.rows, panel.params)
          : t('PARAM_ModifiedFilter_Inactive')}
      </p>
      {#if panel.active && panel.rows}
        <div class="list">
          <Tree
            source="param/filter/results"
            args={{ open: kept.opened, round: panel.round }}
            label={t('PARAM_ModifiedFilter_Header_Results')}
            row={match}
            multiple={false}
            {outdated}
            ontoggle={toggle}
          />
        </div>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .filter {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }

  .list {
    display: flex;
    flex: 1 0 14rem;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  .more {
    color: var(--kit-muted);
  }
</style>
