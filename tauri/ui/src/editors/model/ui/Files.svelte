<!-- The files with models, by what they are for (`ModelSourceList.cs`). It also starts what a click or a link asks for. -->
<script lang="ts">
  import { ApiError, resource, type ListRow } from '$lib/api'
  import {
    Alias,
    aliasMode,
    look,
    EmptyState,
    ErrorPanel,
    Progress,
    t,
    Tabs,
    TextField,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { Job, report } from '$lib/shell'
  import type { ModelList } from '../../../bindings/ed-model/ui_lists'
  import Header from './Header.svelte'
  import { filesCog, item } from './menus'
  import { copyText, run, useModels, useSettings } from './shared.svelte'

  const models = useModels()
  const { api, view, file, shared } = models
  const settings = useSettings()
  const title = $derived(t('MODEL_SourceList_Header'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })

  const choosing = $derived(shared.choosing(view.view))
  const asked = $derived(file.value?.asked)
  let starting: number | undefined
  $effect(() => {
    const choice = asked
    // A second panel refresh can still see the same request before its task takes it away.
    if (!choice || (choice.request !== undefined && starting === choice.request)) return
    starting = choice.request
    void choosing
      .run((options) => api.startTask('model/view/choose', choice, options))
      .then((error) => {
        if (starting === choice.request) starting = undefined
        failed(error)
      })
  })
  /** Why a file can't be read is in the list of its models. */
  function failed(error: ApiError | undefined) {
    if (error && !file.value?.error) report(error)
  }

  const tabs = $derived([
    { id: 'characters', label: t('MODEL_SourceList_Tab_Characters') },
    { id: 'assets', label: t(`MODEL_SourceList_Tab_${file.value?.hasAssets ? 'Assets' : 'Objects'}`) },
    { id: 'parts', label: t('MODEL_SourceList_Tab_Parts') },
    { id: 'mapPieces', label: t('MODEL_SourceList_MapPieces') },
  ])
  const shown = $derived<ModelList>(shared.lists[view.view] ?? 'characters')
  // A link can be to a file of another list
  const chosen = $derived(file.value?.file?.id)
  $effect(() => {
    const has = chosen === undefined ? undefined : file.value?.file?.list
    if (has && has !== 'collisions') shared.lists[view.view] = has
  })

  const sidecar = $derived(/^\s*(edge|grass):/i.exec(search.text)?.[1]?.toLowerCase() as 'edge' | 'grass' | undefined)
  const indexing = new Job<null>()
  const index = resource(() => api.call('model/files/index', { list: shown }))
  let indexed: ModelList | undefined
  $effect(() => {
    // Once, or a list that can't be read is read forever
    if (!sidecar || index.value !== null || indexed === shown) return
    indexed = shown
    void indexing
      .run((options) => api.startTask('model/index-sidecars', { list: shown }, options))
      .then(() => index.refresh())
  })
  // There is no event for each file that is read
  $effect(() => {
    if (!sidecar || index.value?.finished) return
    const timer = setInterval(() => void index.refresh(), 500)
    return () => clearInterval(timer)
  })
  const version = $derived(sidecar ? index.value?.version : undefined)
  $effect(() => {
    if (version !== undefined) void list?.refresh()
  })

  const choose = (row: ListRow) =>
    choosing
      .run((options) =>
        api.startTask('model/view/choose', { view: view.view, file: row.id, load: { kind: 'first' } }, options),
      )
      .then(failed)

  let named = $state.raw<{ file: number; list: ModelList; name: string }>()
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row) return []
    named = { file: row.id, list: shown, name: row.cells[4] ?? '' }
    return [
      item('MODEL_SourceList_Context_Action_Load', () => choose(row)),
      item('MODEL_SourceList_Context_Action_Copy_Name', () => copyText(row.cells[0] ?? ''), {
        tip: t('MODEL_SourceList_Context_Action_Copy_Name_TT'),
      }),
      '-',
      {
        label: t('MODEL_SourceList_Context_Action_Update_Alias_Header'),
        tip: t('MODEL_SourceList_Context_Action_Update_Alias_TT'),
        items: [{ fields: alias }],
      },
    ]
  }
  const aliasStyle = $derived(
    aliasMode(settings.values.ModelEditor_Source_List_Truncate_Aliases, look.Interface_Alias_Wordwrap_Model_Editor),
  )
</script>

{#snippet alias()}
  {#if named}
    <div class="alias">
      <TextField
        value={named.name}
        target={{ file: named.file, list: named.list }}
        label={t('MODEL_SourceList_Alias_Name')}
        placeholder={t('MODEL_SourceList_Alias_Name')}
        oncommit={(name, of) => api.startTask('model/files/set-alias', { ...of, name }).done}
      />
    </div>
  {/if}
{/snippet}

{#snippet row(row: ListRow)}
  <span class="name">{row.cells[0]}{row.cells[2] ? '*' : ''}</span>
  <Alias text={row.cells[1] ?? ''} mode={aliasStyle} />
{/snippet}

{#if file.error && !file.value}
  <ErrorPanel error={file.error} onretry={file.refresh} />
{:else}
  <div class="panel">
    <div class="tabs">
      <Tabs {tabs} selected={shown} label={title} onselect={(id) => (shared.lists[view.view] = id as ModelList)} />
    </div>
    <Header
      {title}
      cog={() => filesCog(settings)}
      tip={t('MODEL_SourceList_Filter_TT')}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    />
    {#if sidecar && index.value && !index.value.finished}
      {const { done, total } = $derived(index.value)}
      <Progress
        value={total ? done / total : null}
        label={t(`MODEL_SourceList_Indexing_${sidecar === 'edge' ? 'Edge' : 'Grass'}`, done, total)}
      />
    {/if}
    {#if sidecar && indexing.error}<ErrorPanel error={indexing.error} compact />{/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      source="model/files"
      args={{ view: view.view, list: shown, ...search }}
      label={title}
      {row}
      multiple={false}
      active={file.value?.file?.id}
      outdated={models.outdated(true)}
      onactivate={choose}
      {menu}
      menuSelects={false}
    >
      {#snippet empty()}
        <EmptyState title={t(search.text ? 'MODEL_List_No_Match' : 'MODEL_List_No_Files')} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .tabs {
    display: flex;
    flex: none;
  }

  .name {
    flex: none;
  }

  .alias {
    width: 18rem;
    padding: 0.2rem 0.6rem;
  }
</style>
