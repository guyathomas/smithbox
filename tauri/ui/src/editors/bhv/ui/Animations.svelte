<!-- The animation records of the file, which its states play (`BhvAnimationList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { IconButton, t, type MenuItem } from '$lib/kit'
  import Records from './Records.svelte'
  import { animationItems } from './menus'
  import { useBhv } from './shared.svelte'

  const bhv = useBhv()
  const info = $derived(bhv.answer.value)
  const shown = $derived(info?.target?.place.kind === 'Animation' ? info.target.object : undefined)

  const menu = (row: ListRow | undefined): MenuItem[] =>
    info?.file
      ? animationItems(bhv, info.file.doc, row?.cells.length ? { object: row.id, index: 0, count: 0 } : undefined)
      : []
  const columns = [
    { title: 'BHV_Column_Index', width: '3rem' },
    { title: 'BHV_Column_Tae_Id', width: 'minmax(4rem, 1fr)' },
    { title: 'BHV_Column_Extra_Ids', width: 'minmax(5rem, 1.5fr)' },
    { title: 'BHV_Column_Blend', width: '3.4rem' },
    { title: 'BHV_Column_Used_By', width: '4rem' },
  ]
</script>

{#snippet cell(row: ListRow, column: number)}
  {const text = $derived(row.cells[column] ?? '')}
  {#if (column === 1 && !text) || (column === 4 && text === '0')}
    <span class="none">{text || t('BHV_Label_None')}</span>
  {:else}
    {text}
  {/if}
{/snippet}

<Records
  {bhv}
  source="bhv/animations"
  title={t('BHV_Window_Animations')}
  tip={t('BHV_AnimationList_Header_TT')}
  searchTip={t('BHV_AnimationList_Filter_TT')}
  jumpTip={t('BHV_AnimationList_Jump_TT')}
  active={shown}
  {columns}
  {cell}
  {menu}
>
  <IconButton
    icon="Plus"
    label={t('BHV_Edit_Add_Animation')}
    tip={t('BHV_Edit_Add_Animation_TT')}
    onclick={() => info?.file && bhv.edit({ kind: 'AddAnimation', file: info.file.doc })}
  />
</Records>

<style>
  .none {
    color: var(--kit-muted);
  }
</style>
