<!-- All objects of a kind, or the table of the selectors with what the character has for their animations
     (`HavokStateMachineView.cs`, `HavokAnimationTableView.cs`, `HavokModifierView.cs` and those beside them). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import {
    Alias,
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    IconButton,
    Progress,
    Select,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import type { BehaviorViewInfo } from '../../../bindings/ed-havok/behavior_ui'
  import { item } from '../../hkx/ui/menus'
  import { actionsOf } from './actions.svelte'
  import { CONTENTS, copyText, run, withSelected, type AnimationSort, type Behavior } from './shared.svelte'
  import Top from './Top.svelte'

  let { behavior, info }: { behavior: Behavior; info: BehaviorViewInfo } = $props()
  const { api, havok, of, options } = untrack(() => behavior)
  // Another kind has another component
  const contents = untrack(() => info.contents)
  const isTable = contents === 'Animations'
  const isModifiers = contents === 'Modifiers'
  const title = $derived(t(CONTENTS.find(({ id }) => id === contents)!.label))
  let list = $state<ReturnType<typeof VirtualList>>()

  const sorts: AnimationSort[] = ['File', 'Name', 'AnimationID', 'State']
  const animations = $derived(info.animations)
  const isRead = $derived(animations.unread === null && !animations.error)
  const reload = () => {
    void options.animations.run((more) => api.startTask('behavior/animations/reload', of, more))
  }
  const count = $derived(info.modifiers.reduce((sum, { count }) => sum + count, 0))
  const classes = $derived([
    { value: '', label: t('HAVOK_Modifiers_All_Types', count) },
    ...info.modifiers.map(({ name, count }) => ({ value: name, label: `${name} (${count})` })),
  ])
  // Another file may have none of the class
  const chosen = $derived(info.modifiers.find(({ name }) => name === options.modifiers)?.name ?? null)
  const args = $derived({
    ...of,
    contents,
    ...options.search,
    ...(isTable ? { sort: options.sort, missing: options.isMissing } : {}),
    ...(isModifiers ? { class: chosen } : {}),
  })

  const actions = actionsOf(untrack(() => behavior))
  // A modifier has rows in the outline of its own
  const show = () =>
    withSelected({ api, of }, ({ object }) => {
      if (object === null) return
      return api.call(isModifiers ? 'behavior/show-modifier' : 'behavior/navigate', { ...of, object })
    })
  const menu = (row: ListRow | undefined): MenuItem[] =>
    row?.cells.length
      ? actions.listed(contents, !!row.cells[3], [
          item('HAVOK_Modifiers_Show_In_Outline', show, { tip: t('HAVOK_UsedBy_Show_In_Outline_TT') }),
          item('HAVOK_FileView_ContextAction_CopyName', () => copyText(row.cells[0] ?? '')),
        ])
      : []

  const columns = $derived([
    'Selector',
    'Animation_ID',
    'Offset',
    'State',
    'Clips',
    'Time_Acts',
    'Files',
    ...(info.hasBasePoses ? ['Base_Pose'] : []),
  ])
</script>

{#snippet object({ cells, vanilla }: ListRow)}
  {const [name = '', tag, alias, off] = $derived(cells)}
  <span class="name"><VanillaMark status={vanilla}>{name}</VanillaMark></span>
  {#if alias}<Alias text={alias} />{/if}
  {#if isModifiers}<span class="muted">{tag}</span>{/if}
  {#if off}<span class="muted">{t('HAVOK_Modifiers_Disabled_Tag')}</span>{/if}
{/snippet}

{#snippet selector({ cells, vanilla }: ListRow)}
  {const [name = '', id, offset, state, clips, acts, files, isPose] = $derived(cells)}
  <span class="cells" {@attach tooltip({ text: t('HAVOK_AnimationTable_Row_TT'), wide: true })}>
    <span class="kit-cut"><VanillaMark status={vanilla}>{name}</VanillaMark></span>
    <span class="kit-cut">{id}</span>
    <span class="kit-cut">{offset}</span>
    <span class="kit-cut">{state}</span>
    <span class="kit-cut">{clips}</span>
    <span class={['kit-cut', { muted: !acts, missing: acts === '0' }]}>{acts || '-'}</span>
    <span class={['kit-cut', { muted: !files, missing: files && files !== clips }]}>
      {files ? `${files}/${clips}` : '-'}
    </span>
    {#if info.hasBasePoses}
      <span class="kit-cut">{t(isPose ? 'HAVOK_AnimationTable_Yes' : 'HAVOK_AnimationTable_No')}</span>
    {/if}
  </span>
{/snippet}

<div class="panel">
  <Top {behavior} {info} {title} onleave={() => list?.focus()}>
    {#if isTable}
      <Select
        value={options.sort}
        options={sorts.map((sort) => ({ value: sort, label: t(`HAVOK_AnimationTable_Sort_${sort}`) }))}
        label={t('HAVOK_Cog_Sort')}
        tip={t('HAVOK_AnimationTable_Sort_TT')}
        onselect={(sort) => (options.sort = sort as AnimationSort)}
      />
      <Checkbox
        checked={options.isMissing}
        tip={t('HAVOK_AnimationTable_Only_Missing_TT')}
        onchange={(checked) => (options.isMissing = checked)}
      >
        {t('HAVOK_AnimationTable_Only_Missing')}
      </Checkbox>
      <IconButton
        icon="Refresh"
        label={t('HAVOK_AnimationTable_Reload')}
        tip={isRead
          ? t('HAVOK_AnimationTable_Reload_TT', animations.character, animations.timeActs, animations.files)
          : t('HAVOK_Cog_Reload_Not_Ready_TT')}
        disabled={options.animations.running}
        onclick={reload}
      />
    {:else if isModifiers && count}
      <Select
        value={chosen ?? ''}
        options={classes}
        label={t('HAVOK_Cog_Type_Filter')}
        tip={t('HAVOK_Modifiers_Type_Filter_TT')}
        onselect={(name) => (options.modifiers = name || null)}
      />
    {/if}
  </Top>
  {#if isTable && options.animations.running}
    <Progress value={null} label={t('HAVOK_AnimationRow_Loading', animations.character)} />
  {:else if isTable && animations.error}
    <div class="failed">
      <span>{t('HAVOK_AnimationRow_Load_Failed', animations.character)}: {animations.error}</span>
      <Button onclick={reload}>{t('HAVOK_AnimationTable_Reload')}</Button>
    </div>
  {:else if isTable && options.animations.error}
    <ErrorPanel error={options.animations.error} compact />
  {/if}
  <div class={['table', { wide: isTable, poses: info.hasBasePoses }]}>
    {#if isTable}
      <div class="cells head" aria-hidden="true">
        {#each columns as column (column)}
          <span class="kit-cut">{t(`HAVOK_AnimationTable_Column_${column}`)}</span>
        {/each}
      </div>
    {/if}
    <VirtualList
      bind:this={list}
      source="behavior/objects"
      {args}
      label={title}
      row={isTable ? selector : object}
      multiple={!isTable && !isModifiers}
      {...info.active === null ? {} : { active: info.active }}
      outdated={havok.outdated}
      onactivate={show}
      {menu}
    >
      {#snippet empty()}
        <EmptyState title={t(isModifiers && !count ? 'HAVOK_Modifiers_None' : 'HAVOK_UI_No_Match')} />
      {/snippet}
    </VirtualList>
  </div>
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

  .muted {
    color: var(--kit-muted);
  }

  .missing {
    color: var(--ImGui_Warning_Text_Color);
  }

  .failed {
    display: flex;
    flex: none;
    gap: 0.6rem;
    align-items: center;
    padding: 0.3rem 0.6rem;
    color: var(--kit-error);
  }

  .table {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
  }

  /* A narrow dock scrolls sideways instead of cutting all columns */
  .wide {
    overflow-x: auto;
    overflow-y: hidden;
  }

  .cells {
    display: grid;
    flex: 1;
    grid-template-columns: 3fr 1fr 1.5fr 2.5fr 0.7fr 0.9fr 0.9fr;
    gap: 0.6rem;
    min-width: 0;
  }

  .poses .cells {
    grid-template-columns: 3fr 1fr 1.5fr 2.5fr 0.7fr 0.9fr 0.9fr 0.8fr;
  }

  .wide > :global(*),
  .wide > .head {
    min-width: 36rem;
  }

  .head {
    flex: none;
    padding: 0.2rem 0.6rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }
</style>
