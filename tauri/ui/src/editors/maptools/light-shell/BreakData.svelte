<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import type { BreakDataReport } from '../../../bindings/ed-map/break-data'

  const { api, view } = useMaps()
  const l = (key: string, ...params: unknown[]) => t('MAP_BreakData_' + key, ...params)
  const page = resource(() => api.call('map/light-shell/page', { view: view.view, created: null }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const data = $derived(page.value)
  let running = $state(false)
  let error = $state.raw<ApiError>()
  let result = $state.raw<BreakDataReport>()

  async function generate(maps: string[] | null) {
    if (running || maps?.length === 0) return
    running = true
    error = undefined
    result = undefined
    try {
      result = await api.startTask('map/break-data/generate', { maps }).done
    } catch (reason) {
      error = ApiError.from(reason)
    } finally {
      running = false
    }
  }
</script>

<div class="break-data" aria-busy={running}>
  {#if page.error}
    <ErrorPanel error={page.error} onretry={page.refresh} />
  {:else if data}
    <Section title={l(data.assets ? 'Assets' : 'Objects')}>
      <p>{l(data.assets ? 'Asset_Description' : 'Object_Description')}</p>
      {#if data.needs_instance}<p>{l('Instance')}</p>{/if}
      <p class="warning">{l('Save')}</p>
      <div class="buttons">
        <Button
          primary
          tip={l('Loaded_TT')}
          disabled={running || !data.loaded.length}
          onclick={() => generate(data.loaded)}
        >
          {l('Loaded')}
        </Button>
        <Button tip={l('All_TT')} disabled={running} onclick={() => generate(null)}>{l('All')}</Button>
      </div>
    </Section>
  {/if}
  {#if error}<ErrorPanel {error} />{/if}
  {#if running}<p role="status">{l('Running')}</p>{/if}
  {#if result}
    <p role="status">{l('Report', result.maps, result.written.length, result.failed.length)}</p>
    {#each result.warnings as warning}<p class="warning">{warning}</p>{/each}
    {#each result.failed as file}
      <strong>{file.name}</strong>
      <ErrorPanel error={ApiError.from(file.error)} compact />
    {/each}
    {#if result.written.length}
      <Section title={l('Written')}>
        {#each result.written as name}<div>{name}</div>{/each}
      </Section>
    {/if}
  {/if}
</div>

<style>
  .break-data {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0.35rem 0;
  }
  .warning {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .buttons :global(button) {
    flex: 1;
  }
</style>
