<script lang="ts">
  import { useProject } from '$lib/api'
  import { settingsOf, useView } from '$lib/shell'
  import { Section } from '$lib/kit'
  import Measure from '$lib/collision/Measure.svelte'
  import { collisionSurfaces } from '$lib/collision/materials.svelte'
  import type { Hover, Page } from '../../../bindings/ed-model/collision'
  import { l, m, mt } from './state.svelte'
  const { page }: { page: Page } = $props()
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Show_Cursor',
    'MapEditor_CollisionEditor_Show_Cursor_Display',
    'MapEditor_CollisionEditor_Cursor_Fill_Alpha',
    'MapEditor_CollisionEditor_Brush_Radius',
  ])
  const config = $derived(prefs.values)
  const active = $derived(page.display.mode !== 'Off')
  const material = $derived(page.display.materials)
  const visible = $derived(config.MapEditor_CollisionEditor_Show_Cursor ?? true)
  const options = $derived(config.MapEditor_CollisionEditor_Show_Cursor_Display ?? false)
  const names = collisionSurfaces()
  const api = useProject()
  const view = useView()
  let hover = $state.raw<Hover | null>(null)
  $effect(() => {
    const id = view.view
    hover = null
    if (!active || !visible) return
    let closed = false
    let timer: ReturnType<typeof setTimeout>
    async function read() {
      try {
        const next = await api.call('model/collision/hover', { view: id })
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
  title={m('Cursor_Header')}
  tip={mt(material ? 'Material_Cursor_Header' : 'Cursor_Header')}
  bind:open={() => visible, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Cursor: open })}
>
  {#if visible}
    {#if !active}<p>{m(material ? 'Material_Cursor_Inactive' : 'Cursor_Inactive')}</p>
    {:else if !hover}<p>{m('Cursor_None')}</p>
    {:else if material}
      <p>{m('Material_Cursor_Face', hover.face.pick.triangle, hover.face.pick.body)}</p>
      <p>{m('Material_Cursor_Material', names.describe(hover.face.material))}</p>
      {#if hover.face.material !== hover.face.original}<p class="warning">
          {m('Material_Cursor_Repainted', names.describe(hover.face.original))}
        </p>{/if}
    {:else}
      <p>{m('Cursor_Point', hover.position.map((n) => n.toFixed(3)).join(', '))}</p>
      <p>{l('Cursor_Moves', hover.vertices, config.MapEditor_CollisionEditor_Brush_Radius ?? 2)}</p>
    {/if}
  {/if}
</Section>
<Section
  title={m('Cursor_Display_Header')}
  tip={mt('Cursor_Display_Header')}
  bind:open={() => options, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Cursor_Display: open })}
>
  {#if options}
    <Measure
      label={m('Cursor_Opacity_Header') + ' (%)'}
      value={config.MapEditor_CollisionEditor_Cursor_Fill_Alpha ?? 20}
      range={{ min: 0, max: 100, step: 1 }}
      onchange={(alpha) => prefs.set({ MapEditor_CollisionEditor_Cursor_Fill_Alpha: alpha })}
    />
  {/if}
</Section>
