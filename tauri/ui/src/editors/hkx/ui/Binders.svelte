<!-- The binders of the chosen category (`HavokBinderView.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, EmptyState, IconButton, t, VanillaMark, VirtualList, type MenuItem } from '$lib/kit'
  import Header from './Header.svelte'
  import { collisionTypes, item, onOff } from './menus'
  import { copyText, run, useHavok, useSettings } from './shared.svelte'
  import { follow } from './follow.svelte'

  const havok = useHavok()
  const settings = useSettings()
  const title = $derived(t('HAVOK_BinderView_Header'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  const info = $derived(havok.info.value)
  const row = $derived(info?.binder?.row)
  follow(havok, 'binders', () => (list && row !== undefined ? { list, row } : undefined))

  const cog = (): MenuItem[] => [
    onOff(settings, 'HavokEditor_BinderList_Display_Full_Path', 'HAVOK_Cog_Full_Paths'),
    onOff(settings, 'HavokEditor_BinderList_Display_Aliases', 'HAVOK_Cog_Show_Aliases'),
    onOff(settings, 'HavokEditor_BinderList_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
    ...(info?.category === 'Map_Collision' ? (['-', collisionTypes(settings)] as const) : []),
  ]
  const menu = (row: ListRow | undefined): MenuItem[] =>
    row
      ? [
          item('HAVOK_FileView_ContextAction_CopyName', () => copyText(row.cells[0] ?? '')),
          item('HAVOK_UI_Copy_Path', () => copyText(row.cells[3] ?? '')),
        ]
      : []
</script>

{#snippet binder({ cells, vanilla }: ListRow)}
  <VanillaMark status={vanilla}>{cells[0]}{cells[2] ? '*' : ''}</VanillaMark>
  <Alias text={cells[1] ?? ''} mode={settings.values.HavokEditor_BinderList_Truncate_Aliases ? 'cut' : 'full'} />
{/snippet}

<div class="panel">
  <Header {title} {cog} onsearch={(text, exact) => (search = { text, exact })} onleave={() => list?.focus()}>
    <IconButton
      icon="Crosshairs"
      label={t('BHV_Cog_Jump_To_Selection')}
      tip={t('HAVOK_BinderView_Jump_TT')}
      disabled={row === undefined}
      onclick={() => row !== undefined && list && run(list.reveal(row))}
    />
  </Header>
  <VirtualList
    bind:this={list}
    source="havok/binders"
    args={{ view: havok.view.view, ...search }}
    label={title}
    row={binder}
    multiple={false}
    active={row}
    outdated={havok.outdated}
    {menu}
    menuSelects={false}
  >
    {#snippet empty()}
      <EmptyState
        title={t(!info?.category ? 'HAVOK_UI_No_Category' : search.text ? 'HAVOK_UI_No_Match' : 'HAVOK_UI_No_Binders')}
      />
    {/snippet}
  </VirtualList>
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
</style>
