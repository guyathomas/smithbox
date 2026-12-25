<!-- The rows of a map pattern of Nightreign over several params, and copies of a whole one (`MapPatternTool`). -->
<script lang="ts">
  import { resource, useProject, type Event } from '$lib/api'
  import {
    Button,
    Combo,
    EmptyState,
    ErrorPanel,
    NumberField,
    Section,
    t,
    Table,
    tooltip,
    type TableColumn,
  } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { MapPattern, PatternRow } from '../../../bindings/ed-map/param-links'
  import { openBase, viewAttachPoint } from './places'

  const api = useProject()

  const outdated = (event: Event, value: { docs: number[] } | null | undefined) =>
    event.kind === 'doc-changed' &&
    event.project === api.id &&
    (!value || event.docs.some((doc) => value.docs.includes(doc)))

  const all = resource(() => api.call('map/patterns'), { outdated })
  const patterns = $derived(all.value?.patterns ?? [])

  let picked = $state<number>()
  const shown = $derived(patterns.some(({ id }) => id === picked) ? picked : patterns[0]?.id)
  const name = ({ id, name }: { id: number; name: string }) => (name.trim() ? `${id}: ${name}` : `${id}`)

  const answer = resource<MapPattern | undefined>(
    () => (shown === undefined ? Promise.resolve(undefined) : api.call('map/pattern', { pattern: shown })),
    { outdated },
  )
  const pattern = $derived(answer.value)

  const columns: TableColumn[] = $derived([
    { id: 'attach', label: t('PARAM_MapPattern_Column_Attach'), share: 4 },
    { id: 'base', label: t('PARAM_MapPattern_Column_Base'), share: 4 },
    { id: 'variation', label: t('PARAM_MapPattern_Column_Variation'), share: 1 },
    { id: 'row', label: t('PARAM_MapPattern_Column_Row'), share: 2 },
  ])

  const go = (param: string, id: number) => void navigate(`param/select/-1/${param}/${id}`, api.id).catch(report)

  /** The ID that the user typed for a copy, and the pattern it was for. */
  let typed = $state<{ pattern: number; id: number }>()
  const next = $derived(Math.max(-1, ...patterns.map(({ id }) => id)) + 1)
  const target = $derived(typed && typed.pattern === shown ? typed.id : next)
  const isTaken = $derived(patterns.some(({ id }) => id === target))

  async function clone(from: number, to: number) {
    await api.call('map/pattern/clone', { pattern: from, target: to })
    // It is in the list once that was asked for again
    picked = to
  }
</script>

{#snippet rows(list: PatternRow[])}
  <div class="rows">
    {#each list as { param, id, text }, at (at)}
      <button type="button" class="link" onclick={() => go(param, id)} {@attach tooltip(t('PARAM_MapPattern_Row_TT'))}>
        {id}: {text}
      </button>
    {/each}
  </div>
{/snippet}

{#if all.error}
  <ErrorPanel error={all.error} onretry={all.refresh} />
{:else if all.value && !patterns.length}
  <EmptyState title={t('PARAM_MapPattern_None')} />
{:else if shown !== undefined}
  <div class="page">
    <Section title={t('PARAM_MapPattern_Pattern_Header')} tip={t('PARAM_MapPattern_Pattern_Header_TT')}>
      <div class="line">
        <Combo
          value={String(shown)}
          options={patterns.map((pattern) => ({ value: String(pattern.id), label: name(pattern) }))}
          label={t('PARAM_MapPattern_Pattern_Header')}
          tip={t('PARAM_MapPattern_Combo_TT')}
          onselect={(value) => (picked = Number(value))}
        />
      </div>
    </Section>
    {#if answer.error}
      <ErrorPanel error={answer.error} onretry={answer.refresh} />
    {:else if pattern}
      <Section title={t('PARAM_MapPattern_Summary_Header')} tip={t('PARAM_MapPattern_Summary_Header_TT')}>
        {#if pattern.shiftingEarth !== null}
          <p>{t('PARAM_MapPattern_Shifting_Earth', pattern.shiftingEarth)}</p>
        {/if}
        {#if pattern.nightlord !== null}<p>{t('PARAM_MapPattern_Nightlord', pattern.nightlord)}</p>{/if}
        <p class="muted">
          {t(
            'PARAM_MapPattern_Counts',
            pattern.playAreas.length,
            pattern.flags.length,
            pattern.sites.length,
            pattern.manual,
          )}
        </p>
      </Section>
      {#if pattern.playAreas.length}
        <Section title={t('PARAM_MapPattern_Play_Area_Header')} tip={t('PARAM_MapPattern_Play_Area_Header_TT')}>
          {@render rows(pattern.playAreas)}
        </Section>
      {/if}
      {#if pattern.flags.length}
        <Section title={t('PARAM_MapPattern_Flags_Header')} tip={t('PARAM_MapPattern_Flags_Header_TT')}>
          {@render rows(pattern.flags)}
        </Section>
      {/if}
      <Section title={t('PARAM_MapPattern_Sites_Header')} tip={t('PARAM_MapPattern_Sites_Header_TT')}>
        {#if pattern.sites.length}
          <div class="sites" style:height="{(Math.min(pattern.sites.length, 15) + 1) * 1.6 + 0.3}rem">
            <Table {columns} label={t('PARAM_MapPattern_Sites_Header')} count={pattern.sites.length} rowHeight={1.6}>
              {#snippet cell(at: number, column: TableColumn)}
                {const site = $derived(pattern.sites[at])}
                {#if site && column.id === 'attach'}
                  {const attach = $derived(site.attach)}
                  <button
                    type="button"
                    class="link kit-cut"
                    disabled={!attach}
                    onclick={() => attach && void viewAttachPoint(api, attach).catch(report)}
                    {@attach tooltip(
                      attach
                        ? t('PARAM_MapPattern_Attach_TT', attach.tiles.join(', '))
                        : t('PARAM_MapPlacement_No_Attach_Row', site.attachId),
                    )}
                  >
                    {attach?.label ?? site.attachId}
                  </button>
                {:else if site && column.id === 'base'}
                  {const base = $derived(site.base)}
                  <button
                    type="button"
                    class="link kit-cut"
                    disabled={!base}
                    onclick={() => base && void openBase(api, base.map, base.variation).catch(report)}
                    {@attach tooltip(t('PARAM_MapPlacement_Open_Base_TT', site.variation))}
                  >
                    {base ? `${base.map} ${base.name}` : site.baseId}
                  </button>
                {:else if site && column.id === 'variation'}
                  <span class="kit-cut">{site.variation}</span>
                {:else if site}
                  <button
                    type="button"
                    class="link kit-cut"
                    onclick={() => go(site.param, site.id)}
                    {@attach tooltip(t('PARAM_MapPattern_Row_TT'))}
                  >
                    {site.id}
                  </button>
                {/if}
              {/snippet}
            </Table>
          </div>
        {:else}
          <p class="muted">{t('PARAM_MapPattern_No_Sites')}</p>
        {/if}
      </Section>
      <Section title={t('PARAM_MapPattern_Clone_Header')} tip={t('PARAM_MapPattern_Clone_Header_TT')}>
        <div class="line">
          <span class="id" {@attach tooltip(t('PARAM_MapPattern_Clone_Target_TT'))}>
            <NumberField
              value={String(target)}
              target={shown}
              label={t('PARAM_MapPattern_Clone_Target')}
              error={isTaken ? t('PARAM_MapPattern_Clone_Taken', target) : undefined}
              oncommit={(text, of) => {
                const id = Number(text)
                if (text.trim() && Number.isInteger(id)) typed = { pattern: of as number, id }
              }}
            />
          </span>
          <Button
            tip={isTaken ? t('PARAM_MapPattern_Clone_Taken', target) : t('PARAM_MapPattern_Clone_TT', shown, target)}
            disabled={isTaken || target < 0}
            onclick={() => void clone(shown, target).catch(report)}
          >
            {t('PARAM_MapPattern_Clone')}
          </Button>
        </div>
      </Section>
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    padding: 0.5rem;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .id {
    width: 8rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .rows {
    display: flex;
    flex-direction: column;
    max-height: 14rem;
    overflow-y: auto;
  }

  .sites {
    min-height: 0;
  }

  .link {
    width: 100%;
    padding: 0.1rem 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .link:disabled {
    color: var(--kit-muted);
    cursor: default;
  }

  .link:not(:disabled):hover,
  .link:focus-visible {
    background: var(--ImGui_Selection_Hover);
  }
</style>
