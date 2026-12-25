<!-- What is selected as a picture, as text or as hexadecimal digits (`FilePreview.cs`). -->
<script lang="ts">
  import { ApiError, useProject } from '$lib/api'
  import { CodeEditor, html, lua } from '$lib/code-editor'
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { FilePreview } from '../../../bindings/ed-files/preview'
  import { readPicture } from './picture'

  interface Props {
    /** Another text when something else is to be shown. */
    of: string
  }
  let { of }: Props = $props()

  const api = useProject()
  const view = useView()

  interface Shown {
    of: string
    preview: FilePreview
    picture: ImageData | null
  }
  let shown = $state.raw<Shown>()
  let error = $state.raw<ApiError>()
  let canvas = $state<HTMLCanvasElement>()

  // What was shown stays until the next is there, so that nothing jumps
  $effect(() => {
    const now = of
    const args = { view: view.view }
    let isOld = false
    let task: { cancel: () => void } | undefined
    async function show() {
      const asked = api.startTask('file/preview', args)
      task = asked
      const preview = await asked.done
      if (isOld) return
      let picture: ImageData | null = null
      if (preview.kind === 'Picture') {
        const pixels = api.startTask('file/preview/picture', args)
        task = pixels
        picture = readPicture(await pixels.done)
      }
      if (isOld) return
      shown = { of: now, preview, picture }
      error = undefined
    }
    show().catch((reason: unknown) => {
      if (isOld) return
      shown = undefined
      error = ApiError.from(reason)
    })
    return () => {
      isOld = true
      task?.cancel()
    }
  })

  $effect(() => {
    if (shown?.picture) canvas?.getContext('2d')?.putImageData(shown.picture, 0, 0)
  })

  const preview = $derived(shown?.preview)
  const language = $derived(
    preview?.kind !== 'Text' ? null : preview.language === 'Lua' ? lua : preview.language === 'Html' ? html : null,
  )
</script>

{#if error}
  <ErrorPanel {error} compact />
{:else if shown && preview}
  {#if preview.kind === 'Picture'}
    <div class="about">{preview.about}</div>
    {#if shown.picture}
      <div class="picture" role="img" aria-label={preview.about}>
        <canvas bind:this={canvas} width={shown.picture.width} height={shown.picture.height}></canvas>
      </div>
    {:else}
      <EmptyState title={t('FILE_ItemViewer_Preview_Texture_Failed')} />
    {/if}
  {:else if preview.kind === 'Text' || preview.kind === 'Hex'}
    <div class="text">
      <CodeEditor
        doc={{ key: shown.of, text: preview.text, version: 0, target: null }}
        {language}
        label={t('FILE_ItemViewer_Preview_Header')}
        lineNumbers={preview.kind === 'Text'}
        readonly
      />
    </div>
  {:else}
    <EmptyState title={preview.kind === 'Message' ? preview.text : t('FILE_ItemViewer_Preview_Unavailable')} />
  {/if}
{/if}

<style>
  .about {
    flex: none;
    color: var(--kit-muted);
  }

  .picture {
    display: flex;
    flex: 1 1 0;
    min-height: 0;
  }

  /* As large as it is, or as large as there is room for */
  canvas {
    max-width: 100%;
    max-height: 100%;
    margin-bottom: auto;
    object-fit: contain;
  }

  .text {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
  }
</style>
