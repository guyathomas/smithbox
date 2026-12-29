<script lang="ts">
  import MaterialBrush from '$lib/collision/MaterialBrush.svelte'
  import { settingsOf } from '$lib/shell'
  import { label, type Panel } from './state.svelte'
  import Cursor from './Cursor.svelte'
  const { page, send, update }: Panel = $props()
  const display = $derived(page.display)
  const layer = $derived(page.layers.find((entry) => entry.layer === display.layer))
  const materials = $derived(
    layer?.counts.map(({ faces, material, color }) => ({ material, color, count: faces })) ?? [],
  )
  const face = $derived(
    page.selected
      ? { ...page.selected.pick, material: page.selected.material, original: page.selected.original }
      : null,
  )
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Material_Overlay',
    'MapEditor_CollisionEditor_Material_Overlay_Alpha',
    'ModelEditor_ViewLowCollision',
    'ModelEditor_ViewHighCollision',
  ])
  const config = $derived(prefs.values)
  const visible = $derived(
    (config.ModelEditor_ViewLowCollision ?? true) || (config.ModelEditor_ViewHighCollision ?? false),
  )
</script>

<MaterialBrush
  layerLabel={label(display.layer)}
  mode={display.mode}
  hidden={display.hidden}
  overlay={config.MapEditor_CollisionEditor_Material_Overlay ?? true}
  opacity={config.MapEditor_CollisionEditor_Material_Overlay_Alpha ?? 55}
  {visible}
  editable={!!layer?.bodies}
  {materials}
  {face}
  update={({ overlay, opacity, ...patch }) => {
    if (overlay !== undefined) prefs.set({ MapEditor_CollisionEditor_Material_Overlay: overlay })
    if (opacity !== undefined) prefs.set({ MapEditor_CollisionEditor_Material_Overlay_Alpha: opacity })
    if (Object.keys(patch).length) void update(patch)
  }}
  assign={(material) => send({ kind: 'Assign', pick: page.selected!.pick, material })}
  clear={() => send({ kind: 'Select', pick: null })}
>
  {#snippet cursor()}<Cursor {page} />{/snippet}
</MaterialBrush>
