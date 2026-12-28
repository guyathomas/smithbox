<script lang="ts">
  import type { PictureInfo } from '$lib/viewport/canvas'
  import { labelPosition } from '$lib/viewport/panels/editor.svelte'
  import type { DistanceLabel } from '../../../bindings/ed-maptools/overlays'
  import { metres } from './distance'
  import { ruler } from './shared'

  let {
    label,
    picture,
    color,
  }: { label: DistanceLabel; picture: PictureInfo; color: { X: number; Y: number; Z: number } } = $props()
  const at = $derived(labelPosition(picture, label.position))
</script>

{#if at}
  <span
    aria-hidden="true"
    style:left={at.x + '%'}
    style:top={at.y + '%'}
    style:color={`rgb(${color.X} ${color.Y} ${color.Z})`}
  >
    {ruler('Label', metres(label.distance, 2))}
  </span>
{/if}

<style>
  span {
    position: absolute;
    pointer-events: none;
    white-space: nowrap;
    text-shadow:
      1px 1px 1px black,
      -1px -1px 1px black;
    transform: translate(0.38rem, -0.38rem);
  }
</style>
