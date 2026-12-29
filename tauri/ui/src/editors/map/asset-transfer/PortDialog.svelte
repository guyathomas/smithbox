<!-- Copies a map piece of another map into one under a number of its own (`MapPiecePortTool.cs`). The Model Browser opens it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Dialog, ErrorPanel, Section, t, TextField, tooltip } from '$lib/kit'
  import { Job } from '$lib/shell'
  import type { MapPiecePortReport, MapTextureScan } from '../../../bindings/ed-maptools/asset_transfer'
  import type { Stamp } from '../../../bindings/ed-maptools/browsers'
  import { run } from '../ui/shared.svelte'
  import { result, reviewTextures, toCopy } from './state.svelte'
  import TextureSummary from './TextureSummary.svelte'

  interface Props {
    /** The map whose folder has the map piece. */
    folder: string
    /** The name of its file. */
    piece: string
    /** The map that gets it. */
    map: string
    /** The Model Browser's preference when the dialog opened. Changes here apply to this copy. */
    copyTextures?: boolean
    /** Keep the reviewed map, document versions and selected parts together. */
    selection?: Stamp
    onclose: () => void
    /** Show the result of the file copy, assignment and texture work. */
    ondone: (report: MapPiecePortReport) => void
  }

  let { folder, piece, map, copyTextures = true, selection, onclose, ondone }: Props = $props()

  const api = useProject()
  let open = $state(true)
  let typed = $state<string>()
  let copies = $state(untrack(() => copyTextures))
  const args = $derived({ folder, piece, map, number: typed ?? null, ...(selection && { selection }) })
  const validation = resource(async () => {
    const input = args
    return { input, plan: await api.call('map/piece-port/plan', input) }
  })
  // The resource retains its previous answer while loading and on errors.
  const plan = $derived(
    !validation.loading && !validation.error && validation.value?.input === args ? validation.value.plan : undefined,
  )
  const scanning = new Job<MapTextureScan>()
  const copying = new Job<MapPiecePortReport>()
  let scan = $state.raw<MapTextureScan>()
  let wasScanned = false

  async function find() {
    scan = await result(scanning, (options) => api.startTask('map/piece-port/scan', { ...args, number: null }, options))
  }
  $effect(() => {
    if (wasScanned || plan?.textures !== 'Copy') return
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
    const checked = plan
    if (!checked?.number || checked.problem) return false
    const isCopied = copies && checked.textures === 'Copy'
    const textures = !isCopied ? ({ kind: 'None' } as const) : scan ? toCopy(scan) : ({ kind: 'Missing' } as const)
    const port = args
    const number = checked.number
    const approved = await reviewTextures(api, port.map, textures)
    if (!approved || !open || port !== args || plan !== checked) return false
    const report = await result(copying, (options) =>
      api.startTask('map/piece-port/run', { ...port, number, textures, ...approved }, options),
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
  blocked={plan?.problem ||
    (!plan && t('MAP_MapPiecePort_ID_Header')) ||
    (scanning.running && t('MAP_MapPiecePort_Scanning'))}
  onapply={apply}
>
  <div class="page">
    <p>{t('MAP_MapPiecePort_Prompt', piece, folder, map)}</p>
    <Section title={t('MAP_MapPiecePort_ID_Header')} tip={t('MAP_MapPiecePort_ID_Header_TT')}>
      {#if validation.error}<ErrorPanel error={validation.error} compact />{/if}
      <div class="number" {@attach tooltip(t('MAP_MapPiecePort_ID_TT', plan?.number.length ?? 6))}>
        <TextField
          value={typed ?? plan?.number ?? ''}
          oncommit={(text) => (typed = text)}
          inputmode="numeric"
          error={plan?.problem ?? undefined}
          label={t('MAP_MapPiecePort_ID_Header')}
        />
      </div>
      {#if plan && !plan.problem}
        <p>{t('MAP_MapPiecePort_New_Name', plan.file, plan.modelName)}</p>
      {/if}
    </Section>
    <Section title={t('MAP_MapPiecePort_Textures_Header')} tip={t('MAP_MapPiecePort_Textures_Header_TT')}>
      <TextureSummary
        texts="MAP_MapPiecePort"
        textures={validation.value?.plan.textures ?? 'Unsupported'}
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
