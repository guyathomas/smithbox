<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Rows, SearchField, t } from '$lib/kit'
  import Part from '$lib/viewport/panels/Part.svelte'
  import { usePreview } from './session.svelte'

  const preview = usePreview()
  const api = preview.api
  const shown = $derived(preview.shown)
  let search = $state({ text: '', exact: false })
  const maps = resource(() => api.call('gparam/viewport/maps', { ...search }), {
    outdated: (e) => e.kind === 'files-changed' && e.project === api.id,
  })
  const rows = $derived(maps.value?.maps ?? [])
  let chosen = $state<string>()
  const switches = $derived(preview.options())

  function words(name: string, ...args: (string | number)[]) {
    return t('GPARAM_ViewportPreview_' + name, ...args)
  }
</script>

{#snippet option(i: number)}
  {const item = $derived(switches[i]!)}
  <Checkbox checked={!!item.checked} tip={item.tip} onchange={item.onselect}>{item.label}</Checkbox>
{/snippet}

<div class="panel">
  <p>{words('Hint')}</p>
  {#if maps.error}<ErrorPanel error={maps.error} compact onretry={maps.refresh} />
  {:else if !maps.value}<p>{t('VIEWPORT_Editor_Loading')}</p>
  {:else if !maps.value.available}<p>{words('No_Maps')}</p>
  {:else}
    <Part title={words('Status_Header')} tip={words('Status_Header_TT')}>
      {#if preview.loading}
        <p>{words('Status_Loading', preview.loading)}</p>
      {:else if shown?.map}
        <p>{words('Status_Loaded', shown.map, shown.count)}</p>
      {:else}
        <p>{words('Status_None')}</p>
      {/if}
      {#if shown?.file}
        <p>{shown.fileMap ? words('File_Map', shown.file, shown.fileMap) : words('File_No_Map', shown.file)}</p>
      {/if}
      {#if shown?.supported === false}<p class="warning">{words('Lighting_Unsupported')}</p>{/if}
    </Part>
    <Part title={words('Map_Header')} tip={words('Map_Header_TT')}>
      <SearchField value={search.text} exact={search.exact} onfilter={(text, exact) => (search = { text, exact })} />
      <div class="maps">
        <Rows count={rows.length} key={(i) => rows[i]?.[0] ?? i}>
          {#snippet row(i)}
            {const entry = $derived(rows[i]!)}
            <button
              type="button"
              aria-pressed={(chosen ?? shown?.map) === entry[0]}
              onclick={() => (chosen = entry[0])}
              ondblclick={() => preview.load(entry[0])}
            >
              {entry[0]}{#if entry[1]}<span>{entry[1]}</span>{/if}
            </button>
          {/snippet}
        </Rows>
      </div>
    </Part>
    <Part title={words('Actions_Header')} tip={words('Actions_Header_TT')}>
      <div class="actions">
        {#each preview.actions(chosen) as action (action.label)}
          <Button icon={action.icon} tip={action.tip} disabled={!!action.disabled} onclick={action.onselect}>
            {action.label}
          </Button>
        {/each}
      </div>
    </Part>
    <Part title={words('Options_Header')} tip={words('Options_Header_TT')}>
      {@render option(0)}
      {@render option(1)}
    </Part>
    <Part title={words('Time_Header')} tip={words('Time_Header_TT')}>
      {@render option(2)}
      {#if shown}<p>{words('Lit_At', shown.hours.toFixed(2))}</p>{/if}
    </Part>
  {/if}
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    padding: 0.6rem;
    min-height: 0;
    overflow: auto;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .warning {
    color: var(--kit-warning);
  }
  .actions {
    display: flex;
    gap: 0.3rem;
    flex-wrap: wrap;
  }
  .actions :global(button) {
    flex: 1;
  }
  .maps {
    height: 10rem;
    display: flex;
    box-sizing: border-box;
    border: 1px solid var(--kit-line);
  }
  .maps :global(.rows) {
    flex: 1;
  }
  .maps button {
    display: flex;
    align-items: center;
    width: 100%;
    height: 100%;
    gap: 0.5rem;
    font: inherit;
    text-align: left;
    color: inherit;
    background: transparent;
    border: 0;
    padding: 0 0.4rem;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
  }
  .maps button span {
    color: var(--kit-muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .maps button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  .maps button[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
</style>
