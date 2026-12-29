<script lang="ts">
  import { resource } from '$lib/api'
  import { useMaps } from '../../map/ui/shared.svelte'
  import { changed } from '../visibility/shared'
  const { api, view } = useMaps()
  const tooltip = resource(() => api.call('map/overlays/quick', view.view), {
    outdated: (e) =>
      changed(e, api, view.view) ||
      (e.kind === 'settings-changed' && (!e.keys.length || e.keys.some((key) => key.startsWith('QuickView_')))),
  })
  let panel = $state<HTMLDivElement>()
  let box = $state<HTMLDivElement>()
  let point = $state.raw<[number, number]>()
  function move(e: PointerEvent) {
    const bounds = panel?.getBoundingClientRect()
    if (
      !bounds ||
      e.clientX < bounds.left ||
      e.clientY < bounds.top ||
      e.clientX > bounds.right ||
      e.clientY > bounds.bottom ||
      document.pointerLockElement
    ) {
      point = undefined
      return
    }
    const axis = (mouse: number, space: number, size: number) =>
      Math.max(0, mouse + size + 18 < space ? mouse + 16 : mouse - size - 12)
    point = [
      axis(e.clientX - bounds.left, bounds.width, box?.offsetWidth ?? 200),
      axis(e.clientY - bounds.top, bounds.height, box?.offsetHeight ?? 60),
    ]
  }
</script>

<svelte:window onpointermove={move} onblur={() => (point = undefined)} />
<div class="panel" data-quick-view bind:this={panel}>
  {#if tooltip.value?.length && point}
    <div class="box" role="tooltip" bind:this={box} style:left={point[0] + 'px'} style:top={point[1] + 'px'}>
      {#each tooltip.value as pair, i (i)}
        <div><strong>{pair[0]}</strong> {pair[1]}</div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .panel {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  .box {
    position: absolute;
    background: var(--ImGui_PopupBg, #191b20);
    border: 1px solid var(--ImGui_Border, #515158);
    padding: 0.4rem 0.6rem;
    max-width: min(36rem, 90%);
    overflow-wrap: anywhere;
  }
  strong {
    margin-inline-end: 0.4rem;
  }
</style>
