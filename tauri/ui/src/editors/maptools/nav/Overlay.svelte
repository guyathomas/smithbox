<script lang="ts">
  import { Button, Checkbox, RangeField, Section, Select } from '$lib/kit'
  import type { ColourBy } from '../../../bindings/ed-maptools/nav'
  import { c, tip, hex, bitText, flags, useLegend, type Panel } from './state.svelte'

  const { page, update }: Panel = $props()
  const d = $derived(page.display)
  const prefix = $derived(page.game === 'Havok' ? '' : page.game + '_')
  const onlyKey = $derived(
    page.game === 'Nvm'
      ? 'Nvm_Only_Picked_Room'
      : page.game === 'Ngp'
        ? 'Ngp_Only_Picked_Mesh'
        : 'Overlay_Only_Selected',
  )
  const target = $derived(page.game === 'Havok' ? page.selected : (page.inspector?.pick.face.entry ?? null))
  const colours: ColourBy[] = ['Flags', 'Type', 'Level', 'Attributes']
  let legend = $state(true)
  function toggle(layer: string, value: boolean) {
    return update({ layers: value ? [...d.layers, layer] : d.layers.filter((l) => l !== layer) })
  }
</script>

{#if !d.shown}<p>{c('Overlay_Off')}</p>{/if}
<Section title={c('Overlay_Header')} tip={tip('Overlay_Header')}>
  <div class="line">
    <span>{c('Overlay_Opacity')}</span>
    <RangeField
      value={d.opacity}
      range={{ min: 5, max: 100, perUnit: 1 }}
      bare
      label={c('Overlay_Opacity')}
      onchange={(opacity) => update({ opacity })}
    />
  </div>
  <Checkbox
    checked={d.only !== null}
    disabled={d.only === null && target === null}
    tip={tip(onlyKey)}
    onchange={(on) => update({ only: on ? target : null })}
  >
    {c(onlyKey)}
  </Checkbox>
  {#if page.game === 'Ngp'}
    <Select
      value={d.colourBy}
      label={c('Ngp_Color_Header')}
      options={colours.map((value) => ({ value, label: c('Ngp_Color_' + value) }))}
      onselect={(value) => update({ colourBy: value as ColourBy })}
    />
  {/if}
</Section>
<Section title={c('Layers_Header')} tip={tip('Layers_Header')}>
  <div class="fields">
    {#each page.layers as layer (layer.key)}
      <Checkbox
        checked={d.layers.includes(layer.key)}
        tip={tip(prefix + 'Layer_' + layer.key)}
        onchange={(v) => toggle(layer.key, v)}
      >
        {#if layer.key !== 'Faces'}
          <span class="swatch" style:background-color={'rgb(' + layer.colour.join(',') + ')'}></span>
        {/if}
        {c(prefix + 'Layer_' + layer.key)}
      </Checkbox>
    {/each}
  </div>
  {#if page.unplacedLinks}
    <p class="warn">{c('Overlay_User_Edges_Without_Target', page.unplacedLinks)}</p>
  {/if}
</Section>
{#if page.legend.length}
  <Section title={c(prefix + 'Legend_Header')} tip={tip(prefix + 'Legend_Header')} bind:open={legend}>
    {#if legend}
      {#each page.legend as entry (entry.value)}
        <div class="line">
          <span>
            <span class="swatch" style:background-color={'rgb(' + entry.colour.join(',') + ')'}></span>
            {page.game === 'Havok'
              ? c('Legend_Entry', hex(entry.value), bitText(entry.value, page.faceBits), entry.faces)
              : c(prefix + 'Legend_Entry', flags(page, entry.value, true), entry.faces)}
          </span>
          <Button tip={tip(prefix + 'Legend_Use')} onclick={() => update(useLegend(page, entry.value))}>
            {c('Legend_Use')}
          </Button>
        </div>
      {/each}
    {/if}
  </Section>
{/if}
