<!-- A colour whose parts are three fields, under the field that the metadata places it at (`FieldColorPicker`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { ColorField, type Color } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { report } from '$lib/shell'

  /** From `references/color.rs`. */
  interface Data {
    label: string
    row: number
    field: string
    color: [number, number, number]
  }

  let { data }: PartProps = $props()

  const api = useProject()
  const { label, row, field, color } = $derived(data as Data)

  const set = ({ r, g, b }: Color, of: { row: number; field: string }) =>
    void api.call('param/references/set-color', { ...of, color: [r, g, b] }).catch(report)
</script>

<span class="color">
  <ColorField value={{ r: color[0], g: color[1], b: color[2], a: 1 }} target={{ row, field }} {label} oncommit={set} />
  <span class="kit-cut">{label}</span>
</span>

<style>
  .color {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    padding: 0.1rem 0;
  }
</style>
