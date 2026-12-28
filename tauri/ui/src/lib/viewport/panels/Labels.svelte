<script lang="ts">
  import type { PictureInfo } from '../canvas'
  import { placeLabels } from './editor.svelte'

  interface Props {
    picture: PictureInfo
    labels: { text: string; position: number[]; selected: boolean }[]
    scale?: number
  }

  const { picture, labels, scale = 1 }: Props = $props()
  let width = $state(0)
  let height = $state(0)
  let line = $state(0)
  const points = $derived(placeLabels(picture, labels, width, height, line))
</script>

<div
  bind:clientWidth={width}
  bind:clientHeight={height}
  class="labels"
  aria-hidden="true"
  style:font-size={`${Math.max(0.25, Math.min(5, scale))}em`}
>
  <i aria-hidden="true" bind:clientHeight={line}></i>
  {#each points as { x, y, label }}
    <span class={{ selected: label.selected }} style:left={`${x}px`} style:top={`${y}px`}>{label.text}</span>
  {/each}
</div>

<style>
  .labels {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
  }
  i {
    display: block;
    height: 1.35em;
  }
  span {
    position: absolute;
    transform: translateX(-50%);
    white-space: nowrap;
    color: white;
    text-shadow:
      0 1px 2px black,
      0 0 3px black;
  }
  .selected {
    color: #ffba51;
    font-weight: bold;
    z-index: 1;
  }
</style>
