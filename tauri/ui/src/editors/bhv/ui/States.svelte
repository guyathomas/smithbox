<!-- The states of the file (`BhvStateList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { IconButton, t, tooltip, type MenuItem } from '$lib/kit'
  import { keyText } from '$lib/shell'
  import Records from './Records.svelte'
  import { stateItems } from './menus'
  import { useBhv } from './shared.svelte'

  const bhv = useBhv()
  const info = $derived(bhv.answer.value)
  const state = $derived(info?.state)

  const menu = (row: ListRow | undefined): MenuItem[] =>
    info?.file
      ? stateItems(bhv, info.file.doc, row?.cells.length ? { object: row.id, index: 0, count: 0 } : undefined)
      : []
  const columns = [
    { title: 'BHV_Column_Index', width: '3rem' },
    { title: 'BHV_Column_ID', width: '3.4rem' },
    { title: 'BHV_Column_Kind', width: '3rem' },
    { title: 'BHV_Column_Animation', width: 'minmax(5rem, 1fr)' },
    { title: 'BHV_Column_Out', width: '2.6rem' },
    { title: 'BHV_Column_In', width: '2.6rem' },
  ]
</script>

{#snippet cell(row: ListRow, column: number)}
  {const text = $derived(row.cells[column] ?? '')}
  {#if column === 5 && text === '0'}
    <span class="none" {@attach tooltip(t('BHV_StateList_No_Incoming_TT'))}>{text}</span>
  {:else if column === 3 && !text}
    <span class="none">{t('BHV_Label_None')}</span>
  {:else}
    {text}
  {/if}
{/snippet}

<Records
  {bhv}
  source="bhv/states"
  title={t('BHV_Window_States')}
  tip={t('BHV_StateList_Header_TT')}
  searchTip={t('BHV_StateList_Filter_TT')}
  jumpTip={t('BHV_StateList_Jump_TT')}
  active={state?.object}
  {columns}
  {cell}
  {menu}
>
  <IconButton
    icon="Plus"
    label={t('BHV_Edit_Add_State')}
    tip={t('BHV_Edit_Add_State_TT')}
    onclick={() => info?.file && bhv.edit({ kind: 'AddState', file: info.file.doc })}
  />
  <IconButton
    icon="Clone"
    label={t('BHV_Edit_Duplicate_State')}
    tip={t('BHV_Edit_Duplicate_State_TT')}
    shortcut={info?.target?.place.kind === 'State' ? keyText('Duplicate') : undefined}
    disabled={!state}
    onclick={() => state && bhv.edit({ kind: 'Duplicate', object: state.object })}
  />
</Records>

<style>
  .none {
    color: var(--kit-muted);
  }
</style>
