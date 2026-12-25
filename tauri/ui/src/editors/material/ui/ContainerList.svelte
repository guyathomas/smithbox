<!-- The binders with materials, MTDs and MATBINs apart (`MaterialContainerList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, t, Tabs, tooltip, VirtualList } from '$lib/kit'
  import Header from './Header.svelte'
  import { exportMenu } from './menus'
  import { run, useMaterials } from './shared.svelte'
  import { exportModified } from './transfer'

  const materials = useMaterials()
  const { api, view, answer } = materials
  const panel = $derived(materials.panel)
  const title = $derived(t('MAT_ContainerList_Header_Containers'))
  let list = $state<ReturnType<typeof VirtualList>>()

  const tabs = $derived((panel?.sources ?? []).map((id) => ({ id, label: t(`MAT_ContainerList_Tab_${id}`) })))
  const choose = (id: string) => {
    const source = panel?.sources.find((source) => source === id)
    if (source) run(api.call('material/view/select-source', { view: view.view, source }))
  }
  const menu = () => exportMenu(panel, (binder) => run(exportModified(api, binder)))
</script>

{#snippet container(row: ListRow)}
  <span
    class="container"
    {@attach tooltip([row.cells[1], row.cells[2] && t('MAT_List_Unsaved_TT')].filter(Boolean).join('\n'))}
  >
    {row.cells[0]}{row.cells[2] ? '*' : ''}
  </span>
{/snippet}

{#snippet page()}
  {#if panel}
    <div class="page">
      <Header
        {title}
        cog={menu}
        search={panel.containerSearch}
        onsearch={(text, exact) =>
          api.call('material/view/search-list', { view: view.view, list: 'Containers', text, exact })}
        onleave={() => list?.focus()}
      />
      <VirtualList
        bind:this={list}
        source="material/containers"
        args={{ view: view.view }}
        label={title}
        row={container}
        multiple={false}
        active={panel.binder ?? undefined}
        outdated={materials.outdated}
        menu={(row) => (row ? menu() : [])}
      >
        {#snippet empty()}<EmptyState title={t('MAT_List_No_Match')} />{/snippet}
      </VirtualList>
    </div>
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  {#if tabs.length > 1}
    <Tabs {tabs} selected={panel.source} label={title} onselect={choose} children={page} />
  {:else}
    {@render page()}
  {/if}
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .container {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
