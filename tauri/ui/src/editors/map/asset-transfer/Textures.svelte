<!-- Finds the textures that a map lacks and copies them from the binders of other maps (`MapTextureTransferTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    confirm,
    ErrorPanel,
    Progress,
    SearchField,
    Section,
    Select,
    t,
    Table,
    tooltip,
    type TableColumn,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { MissingMapTexture } from '../../../bindings/ed-maptools/asset_transfer'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import { result, texturesOf } from './state.svelte'

  const { api, view } = useMaps()
  const shown = $derived(texturesOf(api.id, view.view))
  const settings = settingsOf(['MapEditor_TextureTransfer_SelectionOnly'])
  const info = resource(() => api.call('map/texture-transfer/state', { view: view.view }), {
    outdated: (event) =>
      isOf(event, api.id, view.view) || (event.kind === 'textures-saved' && event.project === api.id),
  })
  const map = $derived(info.value?.map)
  const isBusy = $derived(shown.scanning.running || shown.adding.running)
  const job = $derived(shown.adding.running ? shown.adding : shown.scanning)

  let showsMissing = $state(true)
  let showsNotFound = $state(false)
  let showsProblems = $state(false)

  const scan = $derived(shown.scan)
  const found = resource(
    async () => {
      const names = scan?.missing.map(({ name }) => name) ?? []
      const { search, exact } = shown
      return search ? api.call('map/texture-transfer/find', { names, search, exact }) : names
    },
    { outdated: () => false },
  )
  const rows = $derived.by(() => {
    const names = new Set(found.value)
    return scan?.missing.filter(({ name }) => names.has(name)) ?? []
  })
  const checked = $derived(scan?.missing.filter(({ name }) => !shown.unchecked.has(name)) ?? [])

  const columns: TableColumn[] = [
    { id: 'name', label: '', share: 0.6 },
    { id: 'source', label: '', share: 0.4 },
  ]
  const fileOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)
  const sourceOf = ({ name, sources }: MissingMapTexture) => shown.sources.get(name) ?? sources[0]!

  async function find() {
    if (!map) return
    const [at, name] = [shown, map.name]
    const scan = await result(at.scanning, (options) =>
      api.startTask('map/texture-transfer/scan', { view: view.view }, options),
    )
    if (scan) at.show(name, scan)
  }

  function check(on: boolean) {
    for (const { name } of rows) {
      if (on) shown.unchecked.delete(name)
      else shown.unchecked.add(name)
    }
  }

  async function add() {
    if (!map) return
    const [at, target] = [shown, map]
    const textures = checked.map((texture) => ({ name: texture.name, source: sourceOf(texture) }))
    // The Texture Editor can have changed one since the page was shown
    const now = await api.call('map/texture-transfer/state', { view: view.view })
    const question = t('MAP_TextureTransfer_Confirm', textures.length, target.name, target.binders.join(', '))
    const isSure = await confirm({
      title: t('MAP_TextureTransfer_Confirm_Title'),
      text: now.map?.hasUnsaved ? `${question}\n\n${t('MAP_TextureTransfer_Confirm_Edits')}` : question,
      accept: t('MAP_TextureTransfer_Confirm_Add'),
    })
    if (!isSure) return
    at.added = undefined
    const args = { map: target.name, textures }
    const added = await result(at.adding, (options) => api.startTask('map/texture-transfer/add', args, options))
    if (!added) return
    at.added = added
    // Shows what is still missing
    if (map?.name === target.name) await find()
  }

  function clear() {
    shown.show('', undefined)
    shown.added = undefined
  }
</script>

<p>{t('MAP_TextureTransfer_Description')}</p>
{#if info.error && !info.value}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else if info.value && !map}
  <p>{t('MAP_TextureTransfer_No_Map')}</p>
{:else if map}
  <Section title={t('MAP_TextureTransfer_Map_Header')} tip={t('MAP_TextureTransfer_Map_Header_TT')}>
    <p>{t('MAP_TextureTransfer_Map', map.name, map.key)}</p>
    {#if map.binders.length}
      <p>{t('MAP_TextureTransfer_Targets', map.binders.join(', '))}</p>
    {:else}
      <p class="warning">{t('MAP_TextureTransfer_No_Target')}</p>
    {/if}
  </Section>
  <Section title={t('MAP_TextureTransfer_Scope_Header')} tip={t('MAP_TextureTransfer_Scope_Header_TT')}>
    <Checkbox
      checked={settings.values.MapEditor_TextureTransfer_SelectionOnly ?? false}
      onchange={(on) => settings.set({ MapEditor_TextureTransfer_SelectionOnly: on })}
      tip={t('MAP_TextureTransfer_Selection_Only_TT')}
    >
      {t('MAP_TextureTransfer_Selection_Only')}
    </Checkbox>
  </Section>
  <Section title={t('MAP_TextureTransfer_Actions_Header')} tip={t('MAP_TextureTransfer_Actions_Header_TT')}>
    <div class="buttons">
      <Button
        primary={!scan}
        disabled={isBusy || !map.binders.length}
        onclick={() => run(find())}
        tip={t('MAP_TextureTransfer_Scan_TT')}
      >
        {t('MAP_TextureTransfer_Scan')}
      </Button>
      <Button disabled={isBusy || !scan} onclick={clear} tip={t('MAP_TextureTransfer_Clear_TT')}>
        {t('MAP_TextureTransfer_Clear')}
      </Button>
    </div>
    {#if isBusy}
      <Progress
        value={job.info?.progress ?? null}
        label={t(shown.adding.running ? 'MAP_TextureTransfer_Adding' : 'MAP_TextureTransfer_Scanning')}
        message={job.info?.message ?? ''}
        oncancel={() => job.cancel()}
      />
    {:else if job.error ?? shown.adding.error}
      <ErrorPanel error={(job.error ?? shown.adding.error)!} compact />
    {/if}
    {#if shown.added}
      <p class="report" role="status">{shown.added.text}</p>
      {#if shown.added.errors.length}
        <ul class="kit-selectable">
          {#each shown.added.errors as error, index (index)}<li>{error}</li>{/each}
        </ul>
      {/if}
    {/if}
  </Section>

  {#if scan && shown.map !== map.name}
    <p class="warning">{t('MAP_TextureTransfer_Stale', shown.map)}</p>
  {:else if scan}
    <Section title={t('MAP_TextureTransfer_Summary_Header')} tip={t('MAP_TextureTransfer_Summary_Header_TT')}>
      <p>
        {t(
          'MAP_TextureTransfer_Summary',
          scan.used,
          scan.models,
          scan.present,
          scan.own,
          scan.missing.length,
          scan.notFound.length,
        )}
      </p>
    </Section>
    <Section
      title={t('MAP_TextureTransfer_Missing_Header')}
      tip={t('MAP_TextureTransfer_Missing_Header_TT')}
      bind:open={showsMissing}
    >
      {#if !scan.missing.length}
        <p>{t('MAP_TextureTransfer_None_Missing')}</p>
      {:else}
        <p>{t('MAP_TextureTransfer_Checked', checked.length, scan.missing.length)}</p>
        <div class="buttons">
          <Button
            primary
            disabled={isBusy || !checked.length}
            onclick={() => run(add())}
            tip={t('MAP_TextureTransfer_Add_Checked_TT')}
          >
            {t('MAP_TextureTransfer_Add_Checked', checked.length)}
          </Button>
          <Button disabled={isBusy} onclick={() => check(true)} tip={t('MAP_TextureTransfer_Check_All_TT')}>
            {t('MAP_TextureTransfer_Check_All')}
          </Button>
          <Button disabled={isBusy} onclick={() => check(false)} tip={t('MAP_TextureTransfer_Check_None_TT')}>
            {t('MAP_TextureTransfer_Check_None')}
          </Button>
        </div>
        {#if showsMissing}
          <div class="search">
            <SearchField
              value={shown.search}
              exact={shown.exact}
              onfilter={(search, exact) => ([shown.search, shown.exact] = [search, exact])}
              label={t('MAP_TextureTransfer_Missing_Header')}
            />
          </div>
          <div class="table">
            <Table
              bare
              {columns}
              label={t('MAP_TextureTransfer_Missing_Header')}
              count={rows.length}
              key={(index) => rows[index]?.name ?? index}
              rowHeight={2}
            >
              {#snippet cell(index, column)}
                {const row = $derived(rows[index])}
                {#if row && column.id === 'name'}
                  <div
                    class="cell"
                    {@attach tooltip(
                      t('MAP_TextureTransfer_Row_TT', row.usedBy.join(', '), row.texturePaths.join('\n')),
                    )}
                  >
                    <Checkbox
                      checked={!shown.unchecked.has(row.name)}
                      onchange={(on) => (on ? shown.unchecked.delete(row.name) : shown.unchecked.add(row.name))}
                      label={row.name}
                    />
                    <span class="kit-cut">{row.name}</span>
                  </div>
                {:else if row && row.sources.length > 1}
                  <Select
                    value={sourceOf(row)}
                    options={row.sources.map((path, at) => ({
                      value: path,
                      label: at === 0 ? t('MAP_TextureTransfer_Source_Preferred', fileOf(path)) : fileOf(path),
                    }))}
                    label={row.name}
                    tip={t('MAP_TextureTransfer_Row_Sources_TT', row.sources.length)}
                    onselect={(path) => shown.sources.set(row.name, path)}
                  />
                {:else if row}
                  <div class="cell" {@attach tooltip(t('MAP_TextureTransfer_Row_Source_TT', row.sources[0]))}>
                    <span class="kit-cut">{fileOf(row.sources[0]!)}</span>
                  </div>
                {/if}
              {/snippet}
            </Table>
          </div>
        {/if}
      {/if}
    </Section>
    <Section
      title={t('MAP_TextureTransfer_Not_Found_Header')}
      tip={t('MAP_TextureTransfer_Not_Found_Header_TT')}
      bind:open={showsNotFound}
    >
      <p>{t('MAP_TextureTransfer_Not_Found_Count', scan.notFound.length)}</p>
      {#if showsNotFound && scan.notFound.length}
        <ul class="kit-selectable">
          {#each scan.notFound as texture (texture.name)}
            <li {@attach tooltip(t('MAP_TextureTransfer_Row_TT', texture.usedBy.join(', '), texture.texturePath))}>
              {texture.name}
            </li>
          {/each}
        </ul>
      {/if}
    </Section>
    {#if scan.problems.length}
      <Section
        title={t('MAP_TextureTransfer_Problems_Header')}
        tip={t('MAP_TextureTransfer_Problems_Header_TT')}
        bind:open={showsProblems}
      >
        <p class="warning">{t('MAP_TextureTransfer_Problems_Count', scan.problems.length)}</p>
        {#if showsProblems}
          <ul class="kit-selectable">
            {#each scan.problems as problem, index (index)}<li>{problem}</li>{/each}
          </ul>
        {/if}
      </Section>
    {/if}
  {/if}
{/if}

<style>
  .search {
    display: flex;
    flex: none;
    gap: 0.3rem;
  }

  .table {
    display: flex;
    height: 20rem;
    min-width: 0;
    resize: vertical;
    overflow: hidden;
  }

  .cell {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    min-width: 0;
    height: 100%;
  }
</style>
