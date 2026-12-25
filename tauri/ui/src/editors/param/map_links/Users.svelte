<!-- The map objects that use a row, once somebody had all maps scanned (`PlacementUsersList`). Nothing without the Map
     Editor. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Progress, Rows, t, tooltip } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { PartsWith } from '../../../bindings/ed-map/placement-rules'
  import { scanOf, startScan } from './scan'

  let { of, tip }: { of: PartsWith; tip: string } = $props()

  const api = useProject()
  const scan = scanOf(api)

  // As text: every answer of the panel makes a new object with the same content
  const asked = $derived(JSON.stringify(of))
  const found = resource(() => {
    void scan.round
    return api.call('map/session-parts', { with: JSON.parse(asked) as PartsWith })
  })
  const parts = $derived(found.value?.parts)
  const time = (at: number) => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
</script>

{#if found.error?.code !== 'NotLoaded'}
  <div class="users">
    <div class="line">
      <span {@attach tooltip(tip)}>{t('PARAM_RandomAppear_Used_By')}</span>
      {#if !scan.running}
        <Button tip={t('PARAM_RandomAppear_Scan_TT')} onclick={() => startScan(api)}>
          {t(found.value ? 'PARAM_RandomAppear_Rescan' : 'PARAM_RandomAppear_Scan')}
        </Button>
        {#if found.value}
          <span class="muted">{t('PARAM_RandomAppear_Scanned_At', time(found.value.scannedAt))}</span>
        {/if}
      {/if}
    </div>
    {#if scan.running}
      <Progress
        value={scan.info?.progress ?? null}
        label={t('PARAM_RandomAppear_Scan')}
        message={scan.info?.message}
        oncancel={() => scan.cancel()}
      />
    {/if}
    {#if scan.error ?? found.error}<ErrorPanel error={(scan.error ?? found.error)!} compact />{/if}
    {#if parts?.length === 0}
      <span class="muted">{t('PARAM_RandomAppear_Unused')}</span>
    {:else if parts}
      <div class="list" style:height="{Math.min(parts.length, 8) * 1.5}rem">
        <Rows count={parts.length} rowHeight={1.5} aria-label={t('PARAM_RandomAppear_Used_By')}>
          {#snippet row(at: number)}
            {const part = $derived(parts[at])}
            {#if part}
              <button
                type="button"
                class="user kit-cut"
                onclick={() => void navigate(`map/select/${part.map}/${part.name}/Part`, api.id).catch(report)}
                {@attach tooltip(t('PARAM_RandomAppear_User_TT', part.class))}
              >
                {part.map}: {part.name}{part.entityId > 0 ? ` (${part.entityId})` : ''}
              </button>
            {/if}
          {/snippet}
        </Rows>
      </div>
    {/if}
  </div>
{/if}

<style>
  .users {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 0;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .list {
    min-height: 0;
  }

  .user {
    width: 100%;
    height: 100%;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .user:hover,
  .user:focus-visible {
    background: var(--ImGui_Selection_Hover);
  }
</style>
