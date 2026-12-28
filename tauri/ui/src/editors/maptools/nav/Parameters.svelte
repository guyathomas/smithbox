<script lang="ts">
  import { Button, Checkbox, RangeField, Section, Select } from '$lib/kit'
  import type { Parameters } from '../../../bindings/ed-maptools/nav'
  import { c, tip, type Panel } from './state.svelte'
  import { changeShape } from './values'
  const {
    page,
    send,
    set = 'n',
    regenerate = false,
  }: Pick<Panel, 'page' | 'send'> & { set?: 'n' | 'o'; regenerate?: boolean } = $props()
  const p = $derived(page.generation[set])
  const defaults = $derived(page.defaults[set])
  const changed = $derived((Object.keys(defaults) as (keyof Parameters)[]).some((key) => p[key] !== defaults[key]))
  const title = $derived(
    c(page.game === 'Havok' ? 'Generate_Set_' + set.toUpperCase() : page.game + '_Generate_Settings'),
  )
  const links = $derived(
    !!page.roster?.meshLinks &&
      (regenerate ? (set === 'n' ? page.generation.regenLinksN : page.generation.regenLinksO) : p.links),
  )
  let open = $state(false)
  function change(patch: Partial<Parameters>) {
    return send({
      kind: 'Generate',
      edit: { kind: 'Configure', options: { ...page.generation, [set]: { ...p, ...patch } } },
    })
  }
  type Field<T> = { [K in keyof Parameters]: Parameters[K] extends T ? K : never }[keyof Parameters]
  const settings = [
    ['cellSize', 'Cell', 0.1, 1],
    ['cellHeight', 'Cell_Height', 0.02, 0.5],
    ['agentRadius', 'Radius', 0, 2],
    ['agentHeight', 'Height', 0.5, 8],
    ['maxClimb', 'Climb', 0, 3],
    ['maxSlope', 'Slope', 5, 89, 1, '°'],
    ['maxEdgeLength', 'Edge', 0, 30, 0.1],
    ['maxEdgeError', 'Edge_Error', 0.1, 3],
    ['minRegionArea', 'Min_Region', 0, 50, 0.1, 'm²'],
    ['mergeRegionArea', 'Merge_Region', 0, 200, 0.1, 'm²'],
  ] as const
</script>

{#snippet number(key: Field<number>, name: string, min: number, max: number, step = 0.01, unit = 'm')}
  {const label = $derived(c('Generate_' + name))}
  <div class="line" title={tip('Generate_' + name)}>
    <span>{label}</span>
    <RangeField {label} bare range={{ min, max, step }} value={p[key]} onchange={(value) => change({ [key]: value })} />
    <span>{unit}</span>
  </div>
{/snippet}
{#snippet toggle(key: Field<boolean>, name: string)}
  <Checkbox checked={p[key]} tip={tip('Generate_' + name)} onchange={(v) => change({ [key]: v })}>
    {c('Generate_' + name)}
  </Checkbox>
{/snippet}

<Section title={c(changed ? 'Generate_Settings_Changed' : 'Generate_Settings_Default', title)} bind:open>
  {#if open}
    {#each settings as [key, name, min, max, step, unit] (key)}
      {@render number(key, name, min, max, step, unit)}
    {/each}
    {@render toggle('snapToCollision', 'Snap')}
    <Select
      label={c('Generate_Shape')}
      tip={tip('Generate_Shape')}
      value={p.triangular ? 'Triangles' : 'Tiles'}
      options={['Triangles', 'Tiles'].map((value) => ({ value, label: c('Generate_Shape_' + value) }))}
      onselect={(v) => change(changeShape(p, v === 'Triangles'))}
    />
    {#if p.triangular}
      {@render number('triangleEdge', 'Triangle_Edge', 0, 30, 0.1)}
    {:else}
      {@render number('maxVerticesPerFace', 'Max_Corners', 3, 6, 1, '')}
      {@render number('faceSize', 'Face_Size', 0, 10, 0.1)}
      {@render toggle('trianglesOnly', 'Triangles_Only')}
    {/if}
    {@render number('contourError', 'Contour', 0, 1)}
    {#if p.contourError > 0}{@render number('contourMinEdge', 'Contour_Edge', 0.1, 4)}{/if}
    {@render toggle('simplify', 'Simplify')}
    {#if p.simplify}{@render number('simplifyError', 'Simplify_Error', 0.02, 1)}{/if}
    {@render number('spill', 'Spill', 0, 1)}
    {#if page.roster?.meshLinks && !regenerate}{@render toggle('links', 'Links')}{/if}
    {#if links}
      {@render number('jumpHeight', 'Jump_Height', 0, 5, 0.1)}
      {@render number('fallHeight', 'Fall_Height', 0, 25, 0.1)}
      {@render number('linkReach', 'Link_Reach', 0.5, 12, 0.1)}
    {/if}
    <Button disabled={!changed} tip={tip('Generate_Reset')} onclick={() => change(defaults)}>
      {c('Generate_Reset')}
    </Button>
  {/if}
</Section>
