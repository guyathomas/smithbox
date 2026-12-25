<!-- Below the path of a sampler or texture: where the texture is, and a small picture of it (`MaterialTextureLink.cs`). -->
<script lang="ts">
  import { getContext, untrack } from 'svelte'
  import { ApiError, resource, useProject } from '$lib/api'
  import { IconButton, t, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { TEXTURES, type TexturePart } from '../rows'
  import { isScanEvent } from '../shared.svelte'

  const { data, place }: PartProps = $props()
  const api = useProject()
  const panel = getContext<TexturePart>(TEXTURES)
  const { shared } = panel
  /** Empty without a path. */
  const name = $derived(data as string)

  const SIZE = 128
  const found = resource(async () => (name ? await api.call('material/textures/find', { name }) : undefined), {
    outdated: (event) => isScanEvent(event, api.id),
  })
  // The answer for the last name stays until the next one comes
  const known = $derived(found.value?.name === name ? found.value : undefined)
  $effect(() => {
    if (known) shared.textures.set(known.name, known)
  })
  const where = $derived((known?.containers ?? []).slice(0, 5).join('\n'))

  const canRead = $derived(panel.showsPictures && !!known?.containers.length)
  const reloads = $derived(shared.reloads.get(name) ?? 0)
  let picture = $state.raw<{ url: string; width: number; height: number }>()
  let failure = $state('')
  let seen = untrack(() => reloads)
  $effect(() => {
    if (!canRead) return
    const reload = reloads !== seen
    seen = reloads
    const size = SIZE * Math.ceil(window.devicePixelRatio)
    const task = api.startTask('material/textures/preview', { name, size, reload })
    let url: string | undefined
    let isOver = false
    task.done.then(
      (bytes) => {
        if (isOver) return
        const head = new DataView(bytes)
        url = URL.createObjectURL(new Blob([bytes.slice(8)], { type: 'image/png' }))
        picture = { url, width: head.getUint32(0, true), height: head.getUint32(4, true) }
      },
      (reason: unknown) => {
        if (!isOver) failure = ApiError.from(reason).message
      },
    )
    return () => {
      isOver = true
      picture = undefined
      failure = ''
      // One that has ended can't be cancelled, and that is fine
      void task.cancel().catch(() => undefined)
      if (url) URL.revokeObjectURL(url)
    }
  })

  const line = $derived.by(() => {
    if (!name) return t('MAT_Texture_Preview_Empty')
    if (!known) return ''
    if (!known.containers.length) {
      return t(panel.hasScan ? 'MAT_Texture_Preview_Not_Found' : 'MAT_Texture_Preview_Needs_Scan')
    }
    if (!panel.showsPictures || picture) return ''
    return t(failure ? 'MAT_Texture_Preview_Failed_Line' : 'MAT_Texture_Preview_Loading')
  })
  const tip = $derived.by(() => {
    if (!name) return t('MAT_Texture_Empty_TT')
    if (failure) return `${t('MAT_Texture_Preview_Failed', name)}\n${failure}`
    if (picture) return t('MAT_Texture_Preview_Loaded_TT', name, where)
    if (where) return t('MAT_Texture_Indexed_TT', name, where)
    return panel.hasScan ? t('MAT_Texture_Not_Found_TT', name) : t('MAT_Texture_Scan_TT')
  })
</script>

<div class="texture">
  <IconButton
    plain
    icon="FileImageO"
    label={t('MAT_Texture_Pick')}
    tip={panel.hasScan ? undefined : t('MAT_Texture_Pick_Needs_Scan_TT')}
    disabled={!panel.hasScan}
    onclick={() => panel.pick(place.path, name)}
  />
  {#if canRead}
    <div class="picture" {@attach tooltip({ text: tip, wide: true })}>
      {#if picture}
        <img src={picture.url} alt={name} />
      {:else}
        <span class="muted">{line}</span>
      {/if}
    </div>
    {#if picture}<span class="muted">{picture.width} × {picture.height}</span>{/if}
  {:else}
    <span class={['muted', { missing: name && panel.hasScan && line }]} {@attach tooltip({ text: tip, wide: true })}>
      {line || name}
    </span>
  {/if}
</div>

<style>
  .texture {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.5rem;
    min-width: 0;
  }

  .picture {
    display: grid;
    place-items: center;
    width: 8rem;
    height: 8rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .muted {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .missing {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
