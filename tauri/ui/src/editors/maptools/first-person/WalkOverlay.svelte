<script lang="ts">
  import { keyText } from '$lib/shell'
  import { collisionSurfaces } from '$lib/collision/materials.svelte'
  import type { Walking } from '../../../bindings/ed-maptools/first-person'
  import { l, releaseKey } from './state.svelte'

  let { walking, crosshair, surface }: { walking: Walking; crosshair: boolean; surface: boolean } = $props()
  const names = collisionSurfaces()
  const ground = $derived(
    walking.noclip
      ? l('Surface_Flying')
      : !walking.grounded
        ? l('Surface_Air')
        : walking.material === null
          ? l('Surface_None')
          : names.describe(walking.material),
  )
</script>

{#if crosshair && walking.captured}<div class="crosshair" aria-hidden="true"></div>{/if}
<div class="status" role="status">
  <div>{l(walking.captured ? 'Overlay_Walking' : 'Overlay_Paused', releaseKey())}</div>
  {#if walking.noclip}<div>{l('Overlay_Noclip', keyText('MapEditor_FirstPerson_Noclip'))}</div>{/if}
  {#if surface}<div>{l('Surface', ground)}</div>{/if}
</div>

<style>
  .status,
  .crosshair {
    position: absolute;
    left: 50%;
    pointer-events: none;
  }
  .status {
    width: max-content;
    max-width: 90%;
    text-align: center;
    bottom: 0.65rem;
    padding: 0.3rem 0.65rem;
    color: white;
    background: rgb(0 0 0 / 72%);
    border-radius: 0.25rem;
    transform: translateX(-50%);
  }
  .crosshair {
    top: 50%;
    filter: drop-shadow(0 1px 1px black);
  }
  .crosshair::before,
  .crosshair::after {
    position: absolute;
    content: '';
    background: white;
    width: 15px;
    height: 2px;
    transform: translate(-50%, -50%);
  }
  .crosshair::after {
    transform: translate(-50%, -50%) rotate(90deg);
  }
</style>
