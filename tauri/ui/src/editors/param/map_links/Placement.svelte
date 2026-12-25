<!-- Where a row of Nightreign puts something in the maps (`MapPlacementPanel`). -->
<script lang="ts">
  import { resource, useProject, type Event } from '$lib/api'
  import { Button, Icon, Section, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AttachRow } from '../../../bindings/ed-map/param-links'
  import { openBase, previewInPlace, viewAttachPoint } from './places'
  import { scanOf, startScan } from './scan'
  import { open } from './sections.svelte'
  import Users from './Users.svelte'

  let { view }: { view: number } = $props()

  const api = useProject()
  const scan = scanOf(api)

  const answer = resource(
    () => {
      void scan.round
      return api.call('map/placement', { view })
    },
    {
      outdated: (event: Event, value) =>
        (event.kind === 'view-changed' &&
          event.project === api.id &&
          ((event.editor === 'param' && event.view === view) || event.editor === 'map')) ||
        (event.kind === 'doc-changed' &&
          event.project === api.id &&
          (!value || event.docs.some((doc) => value.docs.includes(doc)))),
    },
  )
  const shown = $derived(answer.value)

  /** The search also tells the panel where the region is. */
  const search = (work: Promise<unknown>) => void work.catch(report).finally(() => answer.refresh())
</script>

{#snippet attachPoint(attach: AttachRow)}
  <p>{t('PARAM_MapPlacement_Region', attach.tile, attach.entityId)}</p>
  {#if !attach.tiles.length}
    <p class="warning"><Icon name="ExclamationTriangle" /> {t('PARAM_MapPlacement_No_Tile', attach.tile)}</p>
  {:else}
    {#if attach.region}
      <p class="muted">{t('PARAM_MapPlacement_Region_Found', attach.region.name, attach.region.map)}</p>
    {:else if attach.isMissing}
      <p class="warning">
        <Icon name="ExclamationTriangle" />
        {t('PARAM_MapPlacement_Region_Missing', attach.tiles.join(', '))}
      </p>
    {/if}
    <div class="line">
      <Button
        tip={t('PARAM_MapPlacement_View_Attach_TT', attach.tiles.join(', '))}
        onclick={() => search(viewAttachPoint(api, attach))}
      >
        {t('PARAM_MapRef_Action_View_In_Map')}
      </Button>
    </div>
  {/if}
{/snippet}

{#if shown}
  <Section title={t('PARAM_MapPlacement_Header')} tip={t('PARAM_MapPlacement_Header_TT')} bind:open={open.placement}>
    {#if open.placement}
      {const attach = $derived(shown.attach)}
      {const base = $derived(shown.base)}
      {#if shown.isSite}
        {#if attach}
          <p>{t('PARAM_MapPlacement_Attach', attach.label)}</p>
        {:else}
          <p class="warning">
            <Icon name="ExclamationTriangle" />
            {t('PARAM_MapPlacement_No_Attach_Row', shown.attachId)}
          </p>
        {/if}
      {/if}
      {#if attach}{@render attachPoint(attach)}{/if}
      {#if base}
        <p>{t('PARAM_MapPlacement_Base', base.map, base.name ? ` (${base.name})` : '', base.variation)}</p>
        {#if !base.isThere}
          <p class="warning"><Icon name="ExclamationTriangle" /> {t('PARAM_MapPlacement_No_Base_Map', base.map)}</p>
        {:else}
          <div class="line">
            <Button
              tip={t('PARAM_MapPlacement_Open_Base_TT', base.variation)}
              onclick={() => void openBase(api, base.map, base.variation).catch(report)}
            >
              {t('PARAM_MapPlacement_Open_Base')}
            </Button>
            {#if attach}
              <Button
                tip={t('PARAM_MapPlacement_Preview_In_Place_TT', base.variation)}
                onclick={() => search(previewInPlace(api, attach, base.map, base.variation))}
              >
                {t('PARAM_MapPlacement_Preview_In_Place')}
              </Button>
            {/if}
            {#if base.parts === null}
              {#if !scan.running}
                <Button tip={t('PARAM_MapPlacement_Scan_TT')} onclick={() => startScan(api)}>
                  {t('PARAM_RandomAppear_Scan')}
                </Button>
              {:else}
                <span class="muted" role="status">{scan.info?.message}</span>
              {/if}
            {:else}
              <span class={base.parts ? 'muted' : 'warning'} {@attach tooltip(t('PARAM_MapPlacement_Scan_TT'))}>
                {base.parts
                  ? t('PARAM_MapPlacement_Variation_Count', base.parts)
                  : t('PARAM_MapPlacement_Variation_Empty', base.variation)}
              </span>
            {/if}
          </div>
        {/if}
      {/if}
      {#if shown.scenario}
        <p {@attach tooltip(t('PARAM_MapPlacement_Scenario_Keys_TT'))}>
          {t('PARAM_MapPlacement_Scenario_Keys', ...shown.scenario)}
        </p>
        <Users of={{ scenario: shown.scenario }} tip={t('PARAM_MapPlacement_Scenario_Used_By_TT')} />
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
