<!-- What is loaded for a viewport, and what uses it. A section of an editor's tools. C#: ResourceListTool. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { ErrorPanel, IconButton, SearchField, Table, Tabs, t, type TableColumn } from '$lib/kit'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import type { MonitorTab, ResourceRow } from '../../../bindings/sb-render/viewport_ui'
  import { changes } from './commands.svelte'

  interface Props {
    viewport: ViewportId
  }

  const { viewport }: Props = $props()

  /** Nothing tells of a resource that nobody uses any more, so the list is read again now and then. */
  const PAUSE = 1000

  let filter = $state({ text: '', exact: false })
  let tab = $state<string>('Resources')
  let selected = $state<string>()

  const answer = resource(
    () =>
      callApp('viewport/resources', {
        viewport,
        tab: tab as MonitorTab,
        filter: filter.text,
        exact: filter.exact,
      }).then((rows) => ({ tab, rows })),
    { outdated: changes(() => viewport, 'Loads') },
  )
  $effect(() => {
    const timer = setInterval(() => {
      if (!answer.loading && !document.hidden) answer.refresh()
    }, PAUSE)
    return () => clearInterval(timer)
  })
  // Not those of the other tab
  const rows = $derived(answer.value?.tab === tab ? answer.value.rows : [])

  const tabs = [
    { id: 'Resources', label: t('REND_Tool_Listener_Tab') },
    { id: 'Meshes', label: t('REND_Tool_Mesh_Provider_Tab') },
  ]
  const column = (id: string, text: string, share?: number): TableColumn => ({
    id,
    share,
    label: t(text),
    tip: t(`${text}_TT`),
  })
  const columns = $derived(
    tab === 'Meshes'
      ? [column('name', 'REND_Mesh_Provider_Tab_Name_Column')]
      : [
          column('name', 'REND_Listener_Tab_Name_Column', 5),
          column('state', 'REND_Listener_Tab_Load_State_Column', 2.5),
          column('access', 'REND_Listener_Tab_Access_Level_Column', 2.5),
          column('uses', 'REND_Listener_Tab_Reference_Count_Column', 2),
          { id: 'unload', label: '', share: 1 },
        ],
  )
  const id = ({ pool, kind, name }: ResourceRow) => `${pool}/${kind}/${name}`

  async function unload({ pool, kind, name }: ResourceRow) {
    await callApp('viewport/unload-resource', { viewport, pool, kind, name })
    answer.refresh()
  }
</script>

{#snippet cell(index: number, { id: part }: TableColumn)}
  {const row = $derived(rows[index]!)}
  {#if part === 'name'}
    {const isSelected = $derived(id(row) === selected)}
    <button
      type="button"
      class={{ selected: isSelected }}
      aria-pressed={isSelected}
      onclick={() => (selected = id(row))}
    >
      {row.name}
    </button>
  {:else if part === 'state'}
    <div class="kit-cut">{t(row.access ? 'REND_Listener_Tab_Loaded_State' : 'REND_Listener_Tab_Unloaded_State')}</div>
  {:else if part === 'access'}
    <div class="kit-cut">{row.access ?? ''}</div>
  {:else if part === 'uses'}
    {row.uses}
  {:else}
    <IconButton
      plain
      icon="Times"
      label={t('REND_Listener_Tab_Action_Unload_TT')}
      disabled={!row.access}
      onclick={() => unload(row)}
    />
  {/if}
{/snippet}

<div class="monitor">
  <SearchField
    value={filter.text}
    exact={filter.exact}
    onfilter={(text, exact) => (filter = { text, exact })}
    error={answer.error?.message}
  />
  <Tabs {tabs} bind:selected={tab} label={t('REND_Tool_Resource_Monitor')}>
    {#snippet children()}
      {#if answer.error && !answer.value}<ErrorPanel error={answer.error} />{/if}
      <div class="list">
        <Table
          {columns}
          {cell}
          count={rows.length}
          key={(index) => id(rows[index]!)}
          rowHeight={1.65}
          label={t('REND_Tool_Resource_Monitor')}
        />
      </div>
    {/snippet}
  </Tabs>
</div>

<style>
  .monitor {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .list {
    height: 20rem;
  }

  button {
    display: block;
    width: 100%;
    overflow: hidden;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .selected {
    color: var(--ImGui_AliasName_Text);
  }
</style>
