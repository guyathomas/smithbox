<script lang="ts">
  import Measure from '$lib/collision/Measure.svelte'
  import { Section } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { collisionSurfaces } from '$lib/collision/materials.svelte'
  import { useMaps } from '../../map/ui/shared.svelte'
  import type { Hover, Page } from '../../../bindings/ed-maptools/collision'
  import { c, tip } from './state.svelte'
  const { page }: { page: Page } = $props()
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Show_Cursor',
    'MapEditor_CollisionEditor_Show_Cursor_Display',
    'MapEditor_CollisionEditor_Cursor_Fill_Alpha',
    'MapEditor_CollisionEditor_Link_Layers',
    'MapEditor_CollisionEditor_Brush_Radius',
  ])
  const config = $derived(prefs.values)
  const names = collisionSurfaces()
  const { api, view } = useMaps()
  const active = $derived(page.display.mode !== 'Off')
  const paint = $derived(page.display.tab === 'Material')
  const layer = $derived(page.display.layer)
  const visible = $derived(config.MapEditor_CollisionEditor_Show_Cursor ?? true)
  const options = $derived(config.MapEditor_CollisionEditor_Show_Cursor_Display ?? false)
  let hover = $state.raw<Hover | null>(null)
  const face = $derived(hover?.face)
  // Cursor movement doesn't change the project or the map selection.
  $effect(() => {
    const id = view.view
    hover = null
    if (!active || !visible) return
    let closed = false
    let timer: ReturnType<typeof setTimeout>
    async function read() {
      try {
        const next = await api.call('map/collision/hover', { view: id })
        if (!closed) hover = next
      } catch {
        if (!closed) hover = null
      }
      if (!closed) timer = setTimeout(read, 120)
    }
    void read()
    return () => {
      closed = true
      clearTimeout(timer)
    }
  })
</script>

<Section
  title={c('Cursor_Header')}
  tip={tip(paint ? 'Material_Cursor_Header' : 'Cursor_Header')}
  bind:open={() => visible, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Cursor: open })}
>
  {#if visible}
    {#if !active}<p>{c(paint ? 'Material_Cursor_Inactive' : 'Cursor_Inactive')}</p>
    {:else if !hover || !face}<p>{c('Cursor_None')}</p>
    {:else}
      <p>{c('Cursor_File', face.file, face.part)}</p>
      {#if paint}
        <p>{c('Material_Cursor_Face', face.triangle, face.body)}</p>
        <p>{c('Material_Cursor_Material', names.describe(face.material))}</p>
        {#if face.material !== face.original}<p class="warning">
            {c('Material_Cursor_Repainted', names.describe(face.original))}
          </p>{/if}
      {:else}
        <p>{c('Cursor_Point', face.position.map((x) => x.toFixed(3)).join(', '))}</p>
        <p>{c('Cursor_Moves', hover.vertices, hover.files, config.MapEditor_CollisionEditor_Brush_Radius ?? 2)}</p>
        {#if layer !== 'FallProtection' && config.MapEditor_CollisionEditor_Link_Layers}
          <p>
            {hover.partner
              ? c(hover.linked ? 'Cursor_Linked' : 'Cursor_Linked_Far', hover.partner, hover.linked)
              : c('Cursor_Linked_None')}
          </p>
        {/if}
      {/if}
    {/if}
  {/if}
</Section>
<Section
  title={c('Cursor_Display_Header')}
  tip={tip('Cursor_Display_Header')}
  bind:open={() => options, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Cursor_Display: open })}
>
  {#if options}
    <Measure
      label={c('Cursor_Opacity_Header') + ' (%)'}
      range={{ min: 0, max: 100, step: 1 }}
      value={config.MapEditor_CollisionEditor_Cursor_Fill_Alpha ?? 20}
      onchange={(alpha) => prefs.set({ MapEditor_CollisionEditor_Cursor_Fill_Alpha: alpha })}
    />
  {/if}
</Section>
