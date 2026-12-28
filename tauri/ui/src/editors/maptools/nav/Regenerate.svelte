<script lang="ts">
  import { Button, Checkbox, ErrorPanel, RangeField, Section, Select } from '$lib/kit'
  import type { GenerateOptions } from '../../../bindings/ed-maptools/nav'
  import { c, tip, useSources, type Panel } from './state.svelte'
  import Parameters from './Parameters.svelte'
  const { page, send }: Pick<Panel, 'page' | 'send'> = $props()
  const sources = useSources(() => page.version)
  const o = $derived(page.generation)
  const ngp = $derived(page.game === 'Ngp')
  const key = $derived(ngp ? 'Ngp_Regen' : 'Regenerate')
  const quarters = $derived(page.roster?.models.some((m) => m.quarters.length))
  function patch(change: Partial<GenerateOptions>) {
    return send({ kind: 'Generate', edit: { kind: 'Configure', options: { ...o, ...change } } })
  }
  type Toggle = { [K in keyof GenerateOptions]: GenerateOptions[K] extends boolean ? K : never }[keyof GenerateOptions]
</script>

{#snippet toggle(field: Toggle, label: string)}
  <Checkbox checked={o[field]} tip={tip(key + '_' + label)} onchange={(v) => patch({ [field]: v })}>
    {c(key + '_' + label)}
  </Checkbox>
{/snippet}
<Section title={c(key + '_Header')} tip={tip(key + '_Header')}>
  {#if sources.error}<ErrorPanel error={sources.error} onretry={sources.refresh} />{/if}
  {#if quarters}
    <p class="warn">{c('Regenerate_Error_Quarters')}</p>
  {:else}
    <Select
      label={c('Regenerate_Collision_Source')}
      tip={tip('Regenerate_Collision_Source')}
      value={o.high ? 'High' : 'Low'}
      options={['Low', 'High'].map((value) => ({ value, label: c('Regenerate_Collision_' + value) }))}
      onselect={(v) => patch({ high: v === 'High' })}
    />
    {#if ngp}
      {@render toggle('seedFromCurrent', 'Seed')}
      {@render toggle('seedNew', 'Seed_New')}
      {@render toggle('keepModels', 'Keep_Meshes')}
      {@render toggle('keepFaceData', 'Keep_Flags')}
      {@render toggle('markSteep', 'Steep')}
      {#if o.markSteep}
        <div class="line" title={tip('Ngp_Steep_Slope')}>
          <span>{c('Ngp_Steep_Slope')}</span>
          <RangeField
            bare
            label={c('Ngp_Steep_Slope')}
            range={{ min: 20, max: 89, step: 1 }}
            value={o.steepSlope}
            onchange={(steepSlope) => patch({ steepSlope })}
          />
          <span>°</span>
        </div>
      {/if}
      {@render toggle('ladders', 'Ladders')}
    {:else}
      {@render toggle('seedFromCurrent', 'Seed_Current')}
      {@render toggle('keepModels', 'Keep_Models')}
      {@render toggle('keepFaceData', 'Keep_Face_Data')}
      {@render toggle('deriveFaceData', 'Derive_Face_Data')}
      <div class="line" title={tip('Regenerate_Current_Face_Height')}>
        <span>{c('Regenerate_Current_Face_Height')}</span>
        <RangeField
          bare
          label={c('Regenerate_Current_Face_Height')}
          range={{ min: 0.25, max: 10, step: 0.01 }}
          value={o.currentFaceHeight}
          onchange={(currentFaceHeight) => patch({ currentFaceHeight })}
        />
        <span>m</span>
      </div>
      {@render toggle('skipRuntimeCuts', 'Skip_Runtime_Cuts')}
      {#if page.roster?.meshLinks}
        {@render toggle('regenLinksN', 'Links_N')}
        {#if page.hasOSet}{@render toggle('regenLinksO', 'Links_O')}{/if}
        {@render toggle('keepLinks', 'Keep_Links')}
      {/if}
      {@render toggle('stitchNeighbours', 'Stitch')}
      {@render toggle('snapBorders', 'Snap_Borders')}
      {#if sources.value?.small}{@render toggle('relatedTiles', 'Related_Tiles')}{/if}
    {/if}
    <Parameters {page} {send} regenerate />
    {#if page.hasOSet}<Parameters {page} {send} regenerate set="o" />{/if}
    {#if !page.pending.length && sources.value}
      <Button
        primary
        disabled={sources.loading}
        tip={tip(key)}
        onclick={() => send({ kind: 'Generate', edit: { kind: 'Regenerate', selection: sources.value!.selection } })}
      >
        {c(key)}
      </Button>
    {/if}
  {/if}
</Section>
