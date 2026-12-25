<!-- An image as the stage draws it, no larger than the space for it. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { sharedOf } from '../ui/shared.svelte'
  import { useImagesVersion } from './shared.svelte'

  interface Props {
    name: string
    /** The size it is shown at. Its own when left out. */
    size?: { width: number; height: number }
  }
  let { name, size }: Props = $props()

  const api = useProject()
  const images = sharedOf(api.id).movieImages
  const version = useImagesVersion()
  let canvas = $state<HTMLCanvasElement>()
  let isThere = $state(false)

  $effect(() => {
    const now = version()
    const image = now === undefined ? undefined : images.get(api, now, name)
    isThere = !!image
    if (!canvas || !image) return
    canvas.width = size?.width || image.width
    canvas.height = size?.height || image.height
    canvas.getContext('2d')!.drawImage(image, 0, 0, canvas.width, canvas.height)
  })
</script>

<span class={{ hidden: !isThere }} role="img" aria-label={name}><canvas bind:this={canvas}></canvas></span>

<style>
  canvas {
    max-width: min(100%, 16rem);
    max-height: 16rem;
    object-fit: contain;
    background: repeating-conic-gradient(#3a3a3a 0% 25%, #2c2c2c 0% 50%) 0 0 / 1rem 1rem;
  }

  .hidden {
    display: none;
  }
</style>
