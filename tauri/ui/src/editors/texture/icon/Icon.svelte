<!-- The icon that a param field's number stands for, beside the field (`TextureReferenceHelper.Hint`). -->
<script lang="ts">
  import { ApiError, resource, useProject } from '$lib/api'
  import { tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { IconOf } from '../../../bindings/ed-texture/icons'
  import { readIcon, type IconPicture } from './picture'

  /** From `references/icons.rs` of ed-param. */
  interface Data {
    of: IconOf
    scale: number
  }

  let { data }: Pick<PartProps, 'data'> = $props()

  const api = useProject()
  const { of, scale } = $derived(data as Data)

  const version = resource(() => api.call('texture/icon/version'), {
    outdated: (event) => {
      if (event.kind === 'doc-changed' || event.kind === 'files-changed' || event.kind === 'textures-saved')
        return event.project === api.id
      return event.kind === 'view-changed' && event.project === api.id && event.editor === 'texture'
    },
  })

  let picture = $state.raw<IconPicture | null>(null)
  let error = $state.raw<ApiError>()
  let canvas = $state<HTMLCanvasElement>()

  /** Text, so that the same icon in a new answer of the grid isn't asked for again. */
  const wanted = $derived(JSON.stringify(of))

  $effect(() => {
    if (version.value === undefined) return
    const task = api.startTask('texture/icon/picture', JSON.parse(wanted) as IconOf)
    let isOld = false
    // The icon before stays until then, so that the rows below don't jump
    const show = (next: IconPicture | null, reason?: ApiError) => {
      if (isOld) return
      picture = next
      error = reason
    }
    task.done.then(
      (answer) => show(readIcon(answer)),
      (reason: unknown) => show(null, ApiError.from(reason)),
    )
    return () => {
      isOld = true
      task.cancel()
    }
  })

  $effect(() => {
    if (picture) canvas?.getContext('2d')?.putImageData(picture.image, 0, 0)
  })
</script>

{#if picture}
  <div class="icon" role="img" aria-label={picture.about} {@attach tooltip({ text: picture.about, wide: true })}>
    <canvas
      bind:this={canvas}
      width={picture.image.width}
      height={picture.image.height}
      style:width="{picture.image.width * scale}px"
    ></canvas>
  </div>
{:else if error}
  <span class="kit-message" role="alert">{error.message}</span>
{/if}

<style>
  .icon {
    width: fit-content;
    max-width: 100%;
  }

  canvas {
    display: block;
    max-width: 100%;
  }
</style>
