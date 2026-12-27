<!-- What a scan says of the textures that a transfer brings along, and whether they are copied. -->
<script lang="ts">
  import { Checkbox, ErrorPanel, Progress, t, tooltip } from '$lib/kit'
  import type { Job } from '$lib/shell'
  import type { MapPartTextures, MapTextureScan } from '../../../bindings/ed-maptools/asset_transfer'

  interface Props {
    /** The start of the keys of its texts, as both dialogs have their own. */
    texts: 'MAP_PartTransfer' | 'MAP_MapPiecePort'
    textures: MapPartTextures
    copies: boolean
    job: Job<MapTextureScan>
    scan: MapTextureScan | undefined
  }

  let { texts, textures, copies = $bindable(), job, scan }: Props = $props()

  const files = $derived(scan?.targets.map((path) => path.slice(path.lastIndexOf('/') + 1)).join(', '))
</script>

{#if textures === 'Shared'}
  <p>{t(`${texts}_Textures_Global`)}</p>
{:else if textures === 'Unsupported'}
  <p class="warning">{t(`${texts}_Textures_Unsupported`)}</p>
{:else}
  <Checkbox checked={copies} onchange={(on) => (copies = on)} tip={t(`${texts}_Copy_Textures_TT`)}>
    {t(`${texts}_Copy_Textures`)}
  </Checkbox>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('MAPTRF_Checking_Textures')}
      message={job.info?.message ?? ''}
      oncancel={() => job.cancel()}
    />
  {:else if !scan}
    {#if job.error}<ErrorPanel error={job.error} compact />{/if}
    <p>{t(`${texts}_Scan_Failed`)}</p>
  {:else if !scan.targets.length}
    <p class="warning">{t(`${texts}_No_Target_Binders`, scan.key)}</p>
  {:else}
    <p>
      {texts === 'MAP_PartTransfer'
        ? t('MAP_PartTransfer_Texture_Summary', scan.used, scan.present, scan.own, scan.missing.length, files)
        : t('MAP_MapPiecePort_Texture_Summary', scan.used, scan.present, scan.missing.length, files)}
    </p>
    {#if scan.notFound.length}
      <p
        class="warning"
        {@attach tooltip(
          scan.notFound
            .slice(0, 30)
            .map(({ name }) => name)
            .join('\n'),
        )}
      >
        {t(`${texts}_Texture_Not_Found`, scan.notFound.length)}
      </p>
    {/if}
    {#each scan.problems.slice(0, 5) as problem, index (index)}<p class="warning">{problem}</p>{/each}
  {/if}
{/if}

<style>
  p {
    margin: 0.2rem 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
