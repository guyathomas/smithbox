<!-- The events of a behavior with where they lead, or its variables (`HavokEventView.cs`, `HavokVariableView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { Button, EmptyState, IconButton, Select, t, tooltip, VanillaMark, VirtualList, type MenuItem } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { BehaviorViewInfo } from '../../../bindings/ed-havok/behavior_ui'
  import { item } from '../../hkx/ui/menus'
  import { actionsOf } from './actions.svelte'
  import { copyText, run, withSelected, type EventFilter, type Behavior } from './shared.svelte'
  import ScriptStatus from './ScriptStatus.svelte'
  import Top from './Top.svelte'

  interface Props {
    behavior: Behavior
    info: BehaviorViewInfo
    /** Some go with the behavior. */
    hasScripts: boolean
  }
  let { behavior, info, hasScripts }: Props = $props()
  const { api, havok, of, options } = untrack(() => behavior)
  // The other list has another component
  const contents = untrack(() => info.contents)
  const isEvents = contents === 'Events'
  const title = $derived(t(`HAVOK_BehaviorView_Tab_${contents}`))
  let list = $state<ReturnType<typeof VirtualList>>()

  // Only offered when the file has duplicate names
  const filters = $derived<EventFilter[]>([
    'All',
    'Used',
    'Unused',
    ...(info.hasDuplicateEvents ? (['Duplicates'] as const) : []),
    ...(hasScripts ? (['NamedByScript', 'NotNamedByScript'] as const) : []),
  ])
  const filter = $derived(filters.includes(options.events) ? options.events : 'All')
  const args = $derived({ ...of, contents, ...options.search, ...(isEvents ? { events: filter } : {}) })

  const copy = () => withSelected({ api, of }, ({ names }) => copyText(names.join('\n')))
  const actions = actionsOf(untrack(() => behavior))
  const add = () => actions.open({ kind: isEvents ? 'AddEvent' : 'AddVariable' })
  const noun = isEvents ? 'Event' : 'Variable'
  const remove = isEvents ? actions.remove.Events : actions.remove.Variables
  const adding = item(`HAVOK_BehaviorActions_Add_${noun}`, add, { tip: t(`HAVOK_BehaviorActions_Add_${noun}_TT`) })
  const copying = item('HAVOK_EventView_Copy_Name', copy, { tip: t('HAVOK_EventView_Copy_Name_TT') })
  const menu = (row: ListRow | undefined): MenuItem[] => {
    if (!row?.cells.length) return [adding]
    if (!isEvents) return [...actions.variable(), copying, adding]
    return [
      copying,
      item('HAVOK_BehaviorActions_Delete_Event', remove, {
        tip: t('HAVOK_BehaviorActions_Delete_Event_TT'),
        shortcut: 'Delete',
        danger: true,
      }),
      adding,
    ]
  }
</script>

{#snippet name({ cells, vanilla }: ListRow)}
  {const [index, text, leads, isDouble, isInScript] = $derived(cells)}
  <span class="name"><VanillaMark status={vanilla}>{index}: {text}</VanillaMark></span>
  {#if isDouble}
    <span class="double" {@attach tooltip({ text: t('HAVOK_EventView_Duplicate_TT'), wide: true })}>
      {t('HAVOK_EventView_Duplicate_Tag')}
    </span>
  {/if}
  {#if isInScript}
    <span class="script" {@attach tooltip(t('HAVOK_EventView_Filter_NamedByScript_TT'))}>
      {t('HAVOK_EventView_Script_Tag')}
    </span>
  {/if}
  <span class="leads kit-cut">{leads}</span>
{/snippet}

<div class="panel">
  <Top {behavior} {info} {title} onleave={() => list?.focus()}>
    {#if isEvents}
      <Select
        value={filter}
        options={filters.map((one) => ({
          value: one,
          label: t(`HAVOK_EventView_Filter_${one}`),
          tip: t(`HAVOK_EventView_Filter_${one}_TT`),
        }))}
        label={t('HAVOK_Cog_Filter')}
        tip={t('HAVOK_EventView_Filter_TT')}
        onselect={(one) => (options.events = one as EventFilter)}
      />
    {/if}
    <IconButton
      icon="Plus"
      label={t(`HAVOK_BehaviorActions_Add_${noun}`)}
      tip={t(`HAVOK_BehaviorActions_Add_${noun}_TT`)}
      onclick={add}
    />
    {#if !isEvents}
      <IconButton
        icon="Clone"
        label={t('HAVOK_BehaviorActions_Duplicate_Variable')}
        tip={t('HAVOK_BehaviorActions_Duplicate_Variable_TT')}
        disabled={info.active === null}
        onclick={actions.duplicate.Variables}
      />
    {/if}
    <IconButton
      icon="Trash"
      label={t(`HAVOK_BehaviorActions_Delete_${noun}`)}
      tip={t(`HAVOK_BehaviorActions_Delete_${noun}_TT`)}
      disabled={info.active === null}
      onclick={remove}
    />
    <IconButton
      icon="Clipboard"
      label={t('HAVOK_EventView_Copy_Name')}
      tip={t('HAVOK_EventView_Copy_Name_TT')}
      disabled={info.active === null}
      onclick={copy}
    />
  </Top>
  {#if isEvents && hasScripts}<ScriptStatus {behavior} />{/if}
  {#if isEvents && !info.events}
    <div class="none">
      <p>{t('HAVOK_EventView_No_Events')}</p>
      {#if info.shared}
        {const { name, link } = $derived(info.shared)}
        <Button tip={t('HAVOK_EventView_Open_Shared_TT')} onclick={() => run(navigate(link, api.id))}>
          {t('HAVOK_EventView_Open_Shared', name)}
        </Button>
      {/if}
    </div>
  {:else}
    <VirtualList
      bind:this={list}
      source="behavior/names"
      {args}
      label={title}
      row={name}
      multiple={isEvents}
      {...info.active === null ? {} : { active: info.active }}
      outdated={havok.outdated}
      {menu}
    >
      {#snippet empty()}<EmptyState title={t('HAVOK_UI_No_Match')} />{/snippet}
    </VirtualList>
  {/if}
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name {
    white-space: nowrap;
  }

  .leads {
    min-width: 0;
    color: var(--kit-muted);
  }

  .double {
    color: var(--ImGui_Warning_Text_Color);
    white-space: nowrap;
  }

  .script {
    color: var(--kit-muted);
    white-space: nowrap;
  }

  .none {
    padding: 0 0.6rem;
  }
</style>
