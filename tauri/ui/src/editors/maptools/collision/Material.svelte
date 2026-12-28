<script lang="ts">
  import MaterialBrush from '$lib/collision/MaterialBrush.svelte'
  import { label, type Panel } from './state.svelte'
  import Cursor from './Cursor.svelte'
  const { page, send, update }: Panel = $props()
  const display = $derived(page.display)
</script>

<MaterialBrush
  layerLabel={label(display.layer)}
  mode={display.mode}
  hidden={display.hidden}
  overlay={display.overlay}
  opacity={display.opacity}
  visible={page.visible.includes(display.layer)}
  materials={page.materials}
  face={page.selected}
  {update}
  frame={() => send({ kind: 'Frame', object: page.selected!.object })}
  assign={(material) => send({ kind: 'Material', material })}
  clear={() => send({ kind: 'ClearSelection' })}
>
  {#snippet cursor()}<Cursor {page} />{/snippet}
</MaterialBrush>
