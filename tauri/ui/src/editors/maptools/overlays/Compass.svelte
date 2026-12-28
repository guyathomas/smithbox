<script lang="ts">
  import { useProject } from '$lib/api'
  import { report } from '$lib/shell'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import type { PictureInfo } from '$lib/viewport/canvas'
  import { compassRotation } from './heading'
  let { cfg, picture }: { cfg: Settings; picture: PictureInfo } = $props()
  const api = useProject()
  const angle = $derived(compassRotation(picture.view, cfg.CompassNorthOffset))
  const offset = $derived(cfg.CompassOffset)
  let url = $state('')
  $effect(() => {
    let active = true
    let object = ''
    void api.bytes('map/overlays/compass').then((bytes) => {
      if (!active) return
      object = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }))
      url = object
    }, report)
    return () => {
      active = false
      if (object) URL.revokeObjectURL(object)
    }
  })
</script>

{#if url}
  <img
    alt=""
    aria-hidden="true"
    src={url}
    style:width={Math.max(1, cfg.CompassSize) + 'px'}
    style:top={offset + 'px'}
    style:right={offset + 'px'}
    style:transform={`rotate(${angle}rad)`}
  />
{/if}

<style>
  img {
    position: absolute;
    pointer-events: none;
    user-select: none;
    height: auto;
  }
</style>
