<script lang="ts">
  import { Button, Checkbox, Section } from '$lib/kit'
  import MaterialPicker from '$lib/collision/MaterialPicker.svelte'
  import { collisionSurfaces } from '$lib/collision/materials.svelte'
  import type { Layer } from '../../../bindings/ed-model/collision'
  import { l, tip, type Panel } from './state.svelte'
  const { page, send }: Panel = $props()
  const names = collisionSurfaces()
  const surfaces = $derived.by(() => {
    const entries = new Map<number, { material: number; High: number; Low: number; color: number[] }>()
    for (const layer of page.layers)
      for (const count of layer.counts) {
        let row = entries.get(count.material)
        if (!row) {
          row = { material: count.material, High: 0, Low: 0, color: count.color }
          entries.set(count.material, row)
        }
        row[layer.layer] = count.faces
      }
    return [...entries.values()].sort((a, b) => a.material - b.material)
  })
  let from = $state<number>()
  let to = $state(0)
  let selected = $state<Record<Layer, boolean>>({ Low: true, High: true })
  const layered = $derived(page.layers.length > 1)
  const entry = $derived(surfaces.find((e) => e.material === from))
  const layers = $derived(page.layers.filter((v) => selected[v.layer] && v.bodies).map((v) => v.layer))
  const faces = $derived(entry ? layers.reduce((n, k) => n + (entry?.[k] ?? 0), 0) : 0)
  async function replace() {
    if (from === undefined || !entry || !faces) return
    if (await send({ kind: 'Remap', from, to, layers })) {
      from = to
      to = 0
    }
  }
</script>

<Section title={l('Remap_Header')} tip={tip('Remap_Header')}>
  {#if !surfaces.length}
    <p>{l('Legend_None')}</p>
  {:else}
    <p>{l('Remap_From')}</p>
    <div class="items">
      {#each surfaces as surface (surface.material)}
        <Button plain={surface.material !== from} onclick={() => (from = surface.material)}>
          <span class="surface" style:background={'rgb(' + surface.color.join(',') + ')'}></span>
          {names.describe(surface.material)} ({layered
            ? l('Remap_Faces_Layered', surface.High, surface.Low)
            : l('Remap_Faces', surface.Low)})
        </Button>
      {/each}
    </div>
    {#if entry}
      <p>{l('Remap_To', names.describe(entry.material))}</p>
      <MaterialPicker value={to} materials={surfaces.map((v) => v.material)} onchange={(v) => (to = v)} />
      {#if layered}
        <div class="row">
          {#each page.layers as layer}
            <Checkbox
              checked={selected[layer.layer]}
              disabled={!layer.bodies}
              onchange={(v) => (selected[layer.layer] = v)}
              tip={tip('Remap_Layers')}
            >
              {l('Remap_' + layer.layer)}
            </Checkbox>
          {/each}
        </div>
      {/if}
      {#if page.changed}<p class="warning">{l('Remap_Pending')}</p>{/if}
      <Button disabled={page.changed || to === from || !faces} onclick={replace} tip={tip('Remap_Apply')}>
        {l('Remap_Apply', faces)}
      </Button>
    {/if}
  {/if}
</Section>
