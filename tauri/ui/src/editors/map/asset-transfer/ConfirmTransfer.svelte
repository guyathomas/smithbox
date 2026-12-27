<!-- What a transfer of parts will write, before it does (`MapPartTransferTool.DisplayConfirm`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { useProject } from '$lib/api'
  import { Dialog, Section, t } from '$lib/kit'
  import { Job, settingsOf } from '$lib/shell'
  import type {
    MapPartTextures,
    MapPartTransferArgs,
    MapPartTransferPlan,
    MapTextureScan,
    MapTexturesToCopy,
  } from '../../../bindings/ed-maptools/asset_transfer'
  import { run } from '../ui/shared.svelte'
  import { result, toCopy } from './state.svelte'
  import TextureSummary from './TextureSummary.svelte'

  interface Props {
    args: MapPartTransferArgs
    plan: MapPartTransferPlan
    textures: MapPartTextures
    onclose: () => void
    onapply: (textures: MapTexturesToCopy) => void
  }

  let { args, plan, textures, onclose, onapply }: Props = $props()

  const api = useProject()
  const settings = settingsOf(['MapEditor_PartTransfer_Copy_Textures'])
  let open = $state(true)
  let copies = $state(untrack(() => settings.values.MapEditor_PartTransfer_Copy_Textures ?? true))
  const job = new Job<MapTextureScan>()
  let scan = $state.raw<MapTextureScan>()

  async function find() {
    scan = await result(job, (options) => api.startTask('map/part-transfer/scan', args, options))
  }
  untrack(() => {
    if (textures === 'Copy') run(find())
  })
  $effect(() => {
    if (open) return
    job.cancel()
    onclose()
  })

  const apply = () =>
    onapply(!copies || textures !== 'Copy' ? { kind: 'None' } : scan ? toCopy(scan) : { kind: 'Missing' })
</script>

<Dialog
  bind:open
  title={t('MAP_PartTransfer_Confirm_Title')}
  apply={t('MAP_PartTransfer_Confirm_Transfer')}
  width={36}
  blocked={(job.running && t('MAPTRF_Checking_Textures')) ||
    (!plan.count && t('MAP_PartTransfer_Confirm_Skipped', plan.skipped))}
  onapply={apply}
>
  <div class="page">
    <p>{t('MAP_PartTransfer_Confirm', plan.count, plan.source, plan.target)}</p>
    <Section title={t('MAP_PartTransfer_Confirm_Ports_Header')} tip={t('MAP_PartTransfer_Confirm_Ports_Header_TT')}>
      {#if plan.isSameFolder}
        <p>{t('MAP_PartTransfer_Confirm_No_Ports')}</p>
      {:else if !plan.ports.length}
        <p>{t('MAP_PartTransfer_Confirm_No_Map_Pieces')}</p>
      {:else}
        <p>{t('MAP_PartTransfer_Confirm_Ports', plan.ports.length)}</p>
        <ul class="kit-selectable">
          {#each plan.ports as port (port.source)}
            <li>{t('MAP_PartTransfer_Confirm_Port_Row', port.source, port.target, port.parts)}</li>
          {/each}
        </ul>
      {/if}
      {#each plan.problems as problem (problem)}<p class="warning">{problem}</p>{/each}
      {#if plan.skipped}
        <p class="warning">{t('MAP_PartTransfer_Confirm_Skipped', plan.skipped)}</p>
      {/if}
    </Section>
    <Section
      title={t('MAP_PartTransfer_Confirm_Textures_Header')}
      tip={t('MAP_PartTransfer_Confirm_Textures_Header_TT')}
    >
      <TextureSummary texts="MAP_PartTransfer" {textures} bind:copies {job} {scan} />
    </Section>
    <p>{t('MAP_PartTransfer_Confirm_Note')}</p>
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

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  ul {
    max-height: 12rem;
    margin: 0;
    padding-left: 1.2rem;
    overflow: auto;
  }
</style>
