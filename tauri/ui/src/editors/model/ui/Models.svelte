<!-- The models in the chosen file (`ModelFileList.cs`). -->
<script lang="ts">
  import { ApiError, type ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, t, VirtualList, type MenuItem } from '$lib/kit'
  import { report } from '$lib/shell'
  import Header from './Header.svelte'
  import { item, modelsCog } from './menus'
  import { run, useModels, useSettings } from './shared.svelte'

  const models = useModels()
  const { api, view, file, shared } = models
  const settings = useSettings()
  const title = $derived(t('MODEL_FileList_Header'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  const choosing = $derived(shared.choosing(view.view))
  const shown = $derived(file.value)

  const load = (row: ListRow) => {
    const of = shown?.file?.id
    if (of === undefined) return
    const args = { view: view.view, file: of, name: row.cells[0] ?? '' }
    void choosing
      .run((options) => api.startTask('model/view/load', args, options))
      .then((error) => error && report(error))
  }
  const again = () => {
    const of = shown?.file?.id
    if (of === undefined) return
    void choosing.run((options) =>
      api.startTask('model/view/choose', { view: view.view, file: of, load: { kind: 'first' } }, options),
    )
  }
  const menu = (row: ListRow | undefined): MenuItem[] =>
    row
      ? [
          item('MODEL_FileList_Context_Load_Action', () => load(row)),
          item('MODEL_FileList_Context_Unload_Action', () => run(api.call('model/view/unload', { view: view.view })), {
            tip: t('MODEL_Root_Unload_TT'),
            disabled: !row.selected,
          }),
        ]
      : []
</script>

{#snippet row(row: ListRow)}
  <span class="name">{row.cells[0]}{row.cells[1] ? '*' : ''}</span>
  <span class="note">{row.cells[2]} {row.cells[3]}</span>
{/snippet}

{#if file.error && !shown}
  <ErrorPanel error={file.error} onretry={file.refresh} />
{:else}
  <div class="panel">
    <Header
      {title}
      cog={() => modelsCog(settings)}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    />
    {#if shown?.error}
      <ErrorPanel error={new ApiError({ code: 'Invalid', message: shown.error, details: null })} onretry={again} />
    {:else}
      <VirtualList
        bind:this={list}
        source="model/file-models"
        args={{ view: view.view, ...search }}
        label={title}
        {row}
        multiple={false}
        outdated={models.outdated(false)}
        onactivate={load}
        {menu}
        menuSelects={false}
      >
        {#snippet empty()}
          {#if !shown?.file}
            <EmptyState title={t('MODEL_List_Choose_File')} />
          {:else if shown.models}
            <EmptyState title={t(search.text ? 'MODEL_List_No_Match' : 'MODEL_List_No_Models')} />
          {/if}
        {/snippet}
      </VirtualList>
    {/if}
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name {
    flex: none;
  }

  .note {
    color: var(--kit-muted);
  }
</style>
