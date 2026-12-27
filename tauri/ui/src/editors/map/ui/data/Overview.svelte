<!-- What the map holds, while no type is chosen (`MsbEntryView.Overview.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import type { MapDataObject, MapDataRandomRow, MapDataVariation } from '../../../../bindings/ed-map/page'
  import Links from '../Links.svelte'
  import { copyText, isOf, run, useMaps } from '../shared.svelte'

  const { api, view, shared } = useMaps()
  const answer = resource(() => api.call('map/data/overview', view.view), {
    outdated: (event, value) =>
      (isOf(event, api.id, view.view) && event.kind === 'view-changed' && event.change !== 'Selection') ||
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.map)),
  })
  const all = $derived(answer.value ?? undefined)
  const number = (value: number) => value.toLocaleString('en-US')

  const links = (objects: MapDataObject[]) =>
    objects.map(({ object, text }, at) => ({
      id: at,
      text,
      tip: t('MAPDAT_Overview_Select_TT'),
      go: () => run(shared.select(api, view.view, object)),
    }))

  function variation({ variation, parts, lots }: MapDataVariation) {
    const about = [variation, number(parts)] as const
    if (lots === null) return { text: t('MAPDAT_Overview_Variation', ...about) }
    if (lots === 0) {
      return {
        text: t('MAPDAT_Overview_Variation_No_Lots', ...about),
        warning: t('MAPDAT_Overview_Variation_No_Lots_TT'),
      }
    }
    const text = t('MAPDAT_Overview_Variation_Lots', ...about, number(lots))
    return parts ? { text } : { text, warning: t('MAPDAT_Overview_Variation_No_Parts_TT') }
  }
  function random({ row, parts, slots }: MapDataRandomRow) {
    if (slots === null) return { text: t('MAPDAT_Overview_Random_Missing', row, number(parts)), isWarning: true }
    if (slots === 0) return { text: t('MAPDAT_Overview_Random_Never', row, number(parts)), isWarning: true }
    return { text: t('MAPDAT_Overview_Random_Row', row, number(parts), slots), isWarning: false }
  }
</script>

{#if answer.error && !all}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if all}
  <div class="page">
    <p class="muted">{t('MAPDAT_Overview')}</p>
    <Section title={t('MAPDAT_Overview_Contents')}>
      <p>{t('MAPDAT_Overview_Counts', ...[all.parts, all.regions, all.events, all.models].map(number))}</p>
      {#if all.added !== null && all.modified !== null}
        <p>{t('MAPDAT_Overview_Changes', number(all.added), number(all.modified))}</p>
      {/if}
    </Section>
    <Section title={t('MAPDAT_Overview_Issues')}>
      {#if all.problems.length}
        <p class={{ warning: all.errors > 0 }}>{t('MAPDAT_Overview_Issue_Counts', all.errors, all.warnings)}</p>
        <Links label={t('MAPDAT_Overview_Issues')} links={links(all.problems)} />
        {#if all.errors + all.warnings > all.problems.length}
          <p class="muted">
            {t('MAPDAT_Overview_More_Issues', all.errors + all.warnings - all.problems.length)}
          </p>
        {/if}
      {:else}
        <p>{t('MAPDAT_Overview_No_Issues')}</p>
      {/if}
    </Section>
    {#if all.placement}
      <Section title={t('MAPDAT_Overview_Placement')}>
        <p>{t('MAPDAT_Overview_Always', number(all.placement.always), number(all.placement.parts))}</p>
        {#if all.placement.variations.length}
          <p class="muted">{t('MAPDAT_Overview_Variations')}</p>
          <ul aria-label={t('MAPDAT_Overview_Variations')}>
            {#each all.placement.variations as one (one.variation)}
              {const { text, warning } = $derived(variation(one))}
              <li class={{ warning: !!warning }} {@attach tooltip(warning)}>{text}</li>
            {/each}
          </ul>
        {/if}
        {#if all.placement.random.length}
          <p class="muted">{t('MAPDAT_Overview_Random')}</p>
          <ul aria-label={t('MAPDAT_Overview_Random')}>
            {#each all.placement.random as one (one.row)}
              {const { text, isWarning } = $derived(random(one))}
              <li class={{ warning: isWarning }}>{text}</li>
            {/each}
          </ul>
        {/if}
      </Section>
    {/if}
    <Section title={t('MAPDAT_Overview_IDs')}>
      {#if all.ids}
        <p>{t('MAPDAT_Overview_ID_Range', number(all.ids), all.firstId, all.lastId)}</p>
        <p>{t('MAPDAT_Overview_Next_ID', all.lastId + 1)}</p>
        {#if all.gaps.length}
          <p class="muted">{t('MAPDAT_Overview_Gaps')}</p>
          <Links
            label={t('MAPDAT_Overview_Gaps')}
            links={all.gaps.map(({ from, to }) => ({
              id: from,
              text:
                from === to
                  ? t('MAPDAT_Overview_Gap_One', from)
                  : t('MAPDAT_Overview_Gap', from, to, number(to - from + 1)),
              tip: t('MAPDAT_Overview_Gap_TT'),
              go: () => copyText(`${from}`),
            }))}
          />
        {/if}
      {:else}
        <p>{t('MAPDAT_Overview_No_IDs')}</p>
      {/if}
    </Section>
    <Section title={t('MAPDAT_Overview_Models')}>
      {#if all.unusedModels}
        <p>{t('MAPDAT_Overview_Unused', all.unusedModels)}</p>
        <Links label={t('MAPDAT_Overview_Models')} links={links(all.unused)} />
        {#if all.unusedModels > all.unused.length}
          <p class="muted">{t('MAPDAT_Overview_More_Unused', all.unusedModels - all.unused.length)}</p>
        {/if}
      {:else}
        <p>{t('MAPDAT_Overview_All_Used')}</p>
      {/if}
      {#if all.mostUsed.length}
        <p class="muted">{t('MAPDAT_Overview_Most_Used')}</p>
        <Links label={t('MAPDAT_Overview_Most_Used')} links={links(all.mostUsed)} />
      {/if}
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.4rem 0.5rem;
    overflow: auto;
  }

  .page > :global(*) {
    flex: none;
  }

  p {
    margin: 0;
  }

  ul {
    margin: 0;
    padding-left: 1.2rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
