<!-- Copies map pieces and objects of another loaded map into the one that the view shows (`MapPartTransferTool.cs`). -->
<script lang="ts">
  import { resource, type Event } from '$lib/api'
  import {
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    Progress,
    SearchField,
    Section,
    Select,
    t,
    Table,
    VirtualList,
    type TableColumn,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type {
    MapPartTransferArgs,
    MapPartTransferPlan,
    MapTexturesToCopy,
  } from '../../../bindings/ed-maptools/asset_transfer'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import ConfirmTransfer from './ConfirmTransfer.svelte'
  import { partsOf, result, reviewTextures } from './state.svelte'

  const { api, view } = useMaps()
  const shown = $derived(partsOf(api.id, view.view))
  const settings = settingsOf([
    'MapEditor_PartTransfer_Move_To_Orb',
    'MapEditor_PartTransfer_Rename_Parts',
    'MapEditor_PartTransfer_Copy_Textures',
  ])
  const isOld = (event: Event) =>
    isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id)

  const maps = resource(() => api.call('map/maps', { view: view.view }), { outdated: isOld })
  const args = $derived<MapPartTransferArgs>({
    view: view.view,
    source: shown.source ?? null,
    parts: [...shown.checked],
  })
  const info = resource(() => api.call('map/part-transfer/state', args), { outdated: isOld })
  const target = $derived(info.value?.target)
  const others = $derived(maps.value?.filter(({ open }) => open && open.doc !== target?.map) ?? [])
  const source = $derived(maps.value?.find(({ open }) => open && open.doc === shown.source))
  const isSame = $derived(!!source && shown.source === target?.map)
  const count = $derived((info.value?.checkedPieces ?? 0) + (info.value?.checkedObjects ?? 0))
  const job = $derived(shown.running)

  let showsParts = $state(true)
  let pending = $state<{ args: MapPartTransferArgs; plan: MapPartTransferPlan }>()

  const columns: TableColumn[] = [
    { id: 'name', label: t('MAPTRF_Name'), share: 0.55 },
    { id: 'model', label: t('MAPTRF_Model'), share: 0.25 },
    { id: 'kind', label: t('MAPTRF_Kind'), share: 0.2 },
  ]

  function pick(name: string) {
    shown.source = maps.value?.find((map) => map.name === name)?.open?.doc
    shown.checked.clear()
  }

  async function check(on: boolean, selected: number | null = null) {
    const at = shown
    if (at.source === undefined) return
    const search = selected === null ? { search: at.search, exact: at.exact } : { search: '', exact: false }
    const found = await api.call('map/part-transfer/find', { source: at.source, ...search, selected })
    for (const part of found) {
      if (on) at.checked.add(part)
      else at.checked.delete(part)
    }
  }

  async function ask() {
    const asked = args
    pending = { args: asked, plan: await api.call('map/part-transfer/plan', asked) }
  }

  async function transfer(args: MapPartTransferArgs, plan: MapPartTransferPlan, textures: MapTexturesToCopy) {
    const at = shown
    const approved = await reviewTextures(api, plan.target, textures)
    if (!approved) return
    at.report = undefined
    at.report = await result(at.running, (options) =>
      api.startTask('map/part-transfer/run', { ...args, plan, textures, ...approved }, options),
    )
  }
</script>

{#snippet option(key: 'Move_To_Orb' | 'Rename_Parts' | 'Copy_Textures')}
  <Checkbox
    checked={settings.values[`MapEditor_PartTransfer_${key}`] ?? false}
    onchange={(on) => settings.set({ [`MapEditor_PartTransfer_${key}`]: on })}
    tip={t(`MAP_PartTransfer_${key}_TT`)}
  >
    {t(`MAP_PartTransfer_${key}`)}
  </Checkbox>
{/snippet}

<p>{t('MAP_PartTransfer_Description')}</p>
{#if info.error && !info.value}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else if info.value && !target}
  <p>{t('MAP_PartTransfer_No_Map')}</p>
{:else if info.value && target}
  <Section title={t('MAP_PartTransfer_Target_Header')} tip={t('MAP_PartTransfer_Target_Header_TT')}>
    <p>{target.alias ? `${target.name} - ${target.alias}` : target.name}</p>
  </Section>
  <Section title={t('MAP_PartTransfer_Source_Header')} tip={t('MAP_PartTransfer_Source_Header_TT')}>
    <div>
      <Select
        value={source?.name ?? ''}
        placeholder={t('MAP_Target_Picker_None')}
        options={(isSame && source ? [source, ...others] : others).map(({ name, alias }) => ({
          value: name,
          label: alias ? `${name}: ${alias}` : name,
        }))}
        label={t('MAP_PartTransfer_Source_Header')}
        onselect={pick}
      />
    </div>
    {#if !source}
      <p>{t('MAP_PartTransfer_No_Source')}</p>
    {:else if isSame}
      <p class="warning">{t('MAP_PartTransfer_Same_Map')}</p>
    {:else}
      {#if info.value.sameFolder}<p>{t('MAP_PartTransfer_Same_Assets', info.value.sameFolder)}</p>{/if}
      {#if !info.value.canPort}<p class="warning">{t('MAP_PartTransfer_No_Map_Pieces')}</p>{/if}
    {/if}
  </Section>
  {#if source && !isSame}
    <Section title={t('MAP_PartTransfer_Options_Header')} tip={t('MAP_PartTransfer_Options_Header_TT')}>
      {@render option('Move_To_Orb')}
      {@render option('Rename_Parts')}
      {#if info.value.textures === 'Copy'}
        {@render option('Copy_Textures')}
      {:else if info.value.textures === 'Shared'}
        <p>{t('MAP_PartTransfer_Textures_Global')}</p>
      {/if}
    </Section>
    <Section title={t('MAP_PartTransfer_Actions_Header')} tip={t('MAP_PartTransfer_Actions_Header_TT')}>
      <p>{t('MAP_PartTransfer_Checked', info.value.checkedPieces, info.value.checkedObjects)}</p>
      <div class="buttons">
        <Button
          primary
          disabled={job.running || !count}
          onclick={() => run(ask())}
          tip={t('MAP_PartTransfer_Transfer_TT')}
        >
          {t('MAP_PartTransfer_Transfer', count)}
        </Button>
        <Button
          disabled={job.running}
          onclick={() => run(check(true, view.view))}
          tip={t('MAP_PartTransfer_Check_Selected_TT')}
        >
          {t('MAP_PartTransfer_Check_Selected')}
        </Button>
        <Button disabled={job.running} onclick={() => shown.checked.clear()} tip={t('MAP_PartTransfer_Check_None_TT')}>
          {t('MAP_PartTransfer_Check_None')}
        </Button>
      </div>
    </Section>
  {/if}
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('MAP_PartTransfer_Progress_Header')}
      message={job.info?.message ?? ''}
      oncancel={() => job.cancel()}
    />
  {:else if job.error}
    <ErrorPanel error={job.error} compact />
  {:else if shown.report}
    <p class="report" role="status">{shown.report.text}</p>
    {#if shown.report.problems.length}
      <ul class="kit-selectable">
        {#each shown.report.problems as problem, index (index)}<li>{problem}</li>{/each}
      </ul>
    {/if}
  {/if}
  {#if source && !isSame}
    <Section
      title={t('MAP_PartTransfer_Parts_Header')}
      tip={t('MAP_PartTransfer_Parts_Header_TT')}
      bind:open={showsParts}
    >
      <p>{t('MAP_PartTransfer_Parts_Count', info.value.pieces, info.value.objects, source.name)}</p>
      {#if showsParts}
        <div class="search">
          <SearchField
            value={shown.search}
            exact={shown.exact}
            onfilter={(search, exact) => ([shown.search, shown.exact] = [search, exact])}
            label={t('MAP_PartTransfer_Parts_Header')}
          />
        </div>
        <div class="buttons">
          <Button disabled={job.running} onclick={() => run(check(true))} tip={t('MAP_PartTransfer_Check_Shown_TT')}>
            {t('MAP_PartTransfer_Check_Shown')}
          </Button>
          <Button disabled={job.running} onclick={() => run(check(false))} tip={t('MAP_PartTransfer_Uncheck_Shown_TT')}>
            {t('MAP_PartTransfer_Uncheck_Shown')}
          </Button>
        </div>
        <div class="table">
          <Table {columns} label={t('MAP_PartTransfer_Parts_Header')}>
            <VirtualList
              source="map/part-transfer/parts"
              args={{ source: shown.source, search: shown.search, exact: shown.exact }}
              label={t('MAP_PartTransfer_Parts_Header')}
              rowHeight={1.7}
              selectable={false}
              outdated={(event) => (isOld(event) ? 'list' : undefined)}
            >
              {#snippet empty()}<EmptyState title={t('MAPTRF_No_Parts')} />{/snippet}
              {#snippet row(row)}
                {const isPiece = $derived(row.cells[2] === 'piece')}
                <div class="kit-table-row line">
                  <div class="cell">
                    <Checkbox
                      checked={shown.checked.has(row.id)}
                      disabled={isPiece && !info.value?.canPort}
                      onchange={(on) => (on ? shown.checked.add(row.id) : shown.checked.delete(row.id))}
                      label={row.cells[0]}
                    />
                    <span class="kit-cut">{row.cells[0]}</span>
                  </div>
                  <div class="cell"><span class="kit-cut">{row.cells[1]}</span></div>
                  <div class="cell">
                    <span class="kit-cut">
                      {t(isPiece ? 'MAP_PartTransfer_Kind_Map_Piece' : 'MAP_PartTransfer_Kind_Object')}
                    </span>
                  </div>
                </div>
              {/snippet}
            </VirtualList>
          </Table>
        </div>
      {/if}
    </Section>
  {/if}
{/if}

{#if pending && info.value}
  {const { args, plan } = $derived(pending)}
  <ConfirmTransfer
    {args}
    {plan}
    textures={info.value.textures}
    onclose={() => (pending = undefined)}
    onapply={(textures) => run(transfer(args, plan, textures))}
  />
{/if}

<style>
  .search {
    display: flex;
    flex: none;
  }

  .table {
    display: flex;
    height: 22rem;
    min-width: 0;
    resize: vertical;
    overflow: hidden;
  }

  /* The list scrolls, not the table around it. Its bar is always there, in line with the titles */
  .table :global(.body) {
    display: flex;
    overflow: hidden;
  }

  .table :global(.kit-list) {
    overflow-x: hidden;
    overflow-y: scroll;
  }

  .line {
    flex: 1;
    min-width: 0;
    margin: 0 -0.4rem;
  }

  .cell {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    min-width: 0;
    padding: 0 0.3rem;
  }
</style>
