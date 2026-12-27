<!-- Copies a map piece of another map into one under a number of its own (`MapPiecePortTool.cs`). The Model Browser opens it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Dialog, ErrorPanel, Section, t, TextField, tooltip } from '$lib/kit'
  import { Job, settingsOf } from '$lib/shell'
  import type { MapPiecePortReport, MapTextureScan } from '../../../bindings/ed-maptools/asset_transfer'
  import { run } from '../ui/shared.svelte'
  import { result, toCopy } from './state.svelte'
  import TextureSummary from './TextureSummary.svelte'

  interface Props {
    /** The map whose folder has the map piece. */
    folder: string
    /** The name of its file. */
    piece: string
    /** The map that gets it. */
    map: string
    onclose: () => void
    /** The caller gives the selected map pieces the new model. */
    ondone: (report: MapPiecePortReport) => void
  }

  let { folder, piece, map, onclose, ondone }: Props = $props()

  const api = useProject()
  const settings = settingsOf(['MapEditor_Model_Selector_Port_Textures'])
  let open = $state(true)
  let typed = $state<string>()
  let copies = $state(untrack(() => settings.values.MapEditor_Model_Selector_Port_Textures ?? true))
  const args = $derived({ folder, piece, map, number: typed ?? null })
  const plan = resource(() => api.call('map/piece-port/plan', args))
  const scanning = new Job<MapTextureScan>()
  const copying = new Job<MapPiecePortReport>()
  let scan = $state.raw<MapTextureScan>()
  let wasScanned = false

  async function find() {
    scan = await result(scanning, (options) => api.startTask('map/piece-port/scan', { ...args, number: null }, options))
  }
  $effect(() => {
    if (wasScanned || plan.value?.textures !== 'Copy') return
    wasScanned = true
    untrack(() => run(find()))
  })
  $effect(() => {
    if (open) return
    scanning.cancel()
    copying.cancel()
    onclose()
  })

  async function apply() {
    const isCopied = copies && plan.value?.textures === 'Copy'
    const textures = !isCopied ? ({ kind: 'None' } as const) : scan ? toCopy(scan) : ({ kind: 'Missing' } as const)
    const report = await result(copying, (options) =>
      api.startTask('map/piece-port/run', { ...args, textures }, options),
    )
    if (report) ondone(report)
    // The dialog says what went wrong
    return !!report
  }
</script>

<Dialog
  bind:open
  title={t('MAP_MapPiecePort_Prompt_Title')}
  apply={t('MAP_MapPiecePort_Confirm')}
  width={34}
  blocked={plan.value?.problem ||
    (!plan.value && t('MAP_MapPiecePort_ID_Header')) ||
    (scanning.running && t('MAP_MapPiecePort_Scanning'))}
  onapply={apply}
>
  <div class="page">
    <p>{t('MAP_MapPiecePort_Prompt', piece, folder, map)}</p>
    <Section title={t('MAP_MapPiecePort_ID_Header')} tip={t('MAP_MapPiecePort_ID_Header_TT')}>
      {#if plan.error}<ErrorPanel error={plan.error} compact />{/if}
      <div class="number" {@attach tooltip(t('MAP_MapPiecePort_ID_TT', plan.value?.number.length ?? 6))}>
        <TextField
          value={typed ?? plan.value?.number ?? ''}
          oncommit={(text) => (typed = text)}
          inputmode="numeric"
          error={plan.value?.problem ?? undefined}
          label={t('MAP_MapPiecePort_ID_Header')}
        />
      </div>
      {#if plan.value && !plan.value.problem}
        <p>{t('MAP_MapPiecePort_New_Name', plan.value.file, plan.value.modelName)}</p>
      {/if}
    </Section>
    <Section title={t('MAP_MapPiecePort_Textures_Header')} tip={t('MAP_MapPiecePort_Textures_Header_TT')}>
      <TextureSummary
        texts="MAP_MapPiecePort"
        textures={plan.value?.textures ?? 'Unsupported'}
        bind:copies
        job={scanning}
        {scan}
      />
    </Section>
    <p>{t('MAP_MapPiecePort_Prompt_Note')}</p>
    {#if copying.running}
      <p role="status">{t('MAP_MapPiecePort_Working', copying.info?.message ?? '')}</p>
    {:else if copying.error}
      <ErrorPanel error={copying.error} compact />
    {/if}
  </div>
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .number {
    width: 12rem;
  }
</style>
