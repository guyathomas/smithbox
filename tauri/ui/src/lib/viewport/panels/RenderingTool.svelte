<!-- How a viewport looks: its light, shadows, effects, materials and camera. A section of an editor's tools.
     C#: ViewportRenderingTool. -->
<script lang="ts">
  import { callApp, resource, type ProjectApi } from '$lib/api'
  import { ErrorPanel, t } from '$lib/kit'
  import { changesSettings, liveSettings } from '$lib/settings'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import CameraPanel from './CameraPanel.svelte'
  import type { About } from './rendering/about'
  import Illumination from './rendering/Illumination.svelte'
  import MapLight from './rendering/MapLight.svelte'
  import MapLights from './rendering/MapLights.svelte'
  import Materials from './rendering/Materials.svelte'
  import PostEffects from './rendering/PostEffects.svelte'
  import SceneLight from './rendering/SceneLight.svelte'
  import Shadows from './rendering/Shadows.svelte'

  interface Props {
    viewport: ViewportId | undefined
    api: ProjectApi
    /** The view of the Map Editor. `null` in the other editors, which borrow the light of a map. */
    view: number | null
  }

  const { viewport, api, view }: Props = $props()

  /** Between two looks at the picture, in milliseconds. */
  const PAUSE = 500

  const settings = liveSettings()
  const facts = resource(async () => (viewport === undefined ? undefined : callApp('viewport/info', viewport)), {
    outdated: () => false,
  })
  const look = resource(async () => (viewport === undefined ? undefined : callApp('viewport/look', viewport)), {
    outdated: () => false,
  })
  $effect(() => {
    if (viewport === undefined) return
    const timer = setInterval(() => {
      if (!look.loading && !document.hidden) look.refresh()
    }, PAUSE)
    return () => clearInterval(timer)
  })
  const withValues = $derived(settings.value?.Viewport_Rendering_Show_Resolved_Values ?? false)
  // Its status names the file
  const withFile = $derived(settings.value?.Viewport_Rendering_Show_Status ?? false)
  const light = resource(
    async () =>
      viewport === undefined
        ? undefined
        : api.call('map/rendering/light', { view, withValues: withValues || withFile }),
    {
      outdated: (event) =>
        changesSettings(event) ||
        event.kind === 'locale-changed' ||
        ((event.kind === 'doc-changed' || event.kind === 'files-changed' || event.kind === 'view-changed') &&
          event.project === api.id),
    },
  )

  const about = $derived<About | undefined>(
    facts.value && {
      settings,
      look: look.value,
      info: facts.value,
      light: light.value,
      hasMaps: view !== null,
    },
  )
  const hasMapLight = $derived(!!light.value?.gparams || !!light.value?.drawParams)
  const error = $derived(facts.error ?? light.error ?? look.error)

  let open = $state<Record<string, boolean>>({})
</script>

{#snippet section(key: string, content: typeof Shadows)}
  {const Content = $derived(content)}
  <details bind:open={() => open[key] ?? false, (isOpen) => (open[key] = isOpen)}>
    <summary>{t(`VIEWPORT_${key}`)}</summary>
    {#if about && open[key]}<div class="content"><Content {about} /></div>{/if}
  </details>
{/snippet}

{#if viewport === undefined}
  <p>{t('VIEWPORT_Rendering_Tool_No_Viewport')}</p>
{:else}
  {#if error}<ErrorPanel {error} />{/if}
  {#if about}
    <div class="panel">
      {#if hasMapLight}{@render section('Menubar_Header_Map_Lighting', MapLight)}{/if}
      {@render section('Menubar_Header_Scene_Lighting', SceneLight)}
      {#if light.value?.volumes}{@render section('Menubar_Header_Global_Illumination', Illumination)}{/if}
      {#if view !== null}{@render section('Rendering_Tab_BTL_Lights', MapLights)}{/if}
      {@render section('Rendering_Tab_Shadows', Shadows)}
      {@render section('Rendering_Tab_Post_Effects', PostEffects)}
      {@render section('Menubar_Header_Materials', Materials)}
      <details bind:open={() => open.camera ?? false, (isOpen) => (open.camera = isOpen)}>
        <summary>{t('VIEWPORT_Menubar_Header_Camera')}</summary>
        {#if open.camera}<div class="content"><CameraPanel {viewport} /></div>{/if}
      </details>
    </div>
  {/if}
{/if}

<style>
  .panel,
  .content {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .content {
    gap: 0.9rem;
    padding: 0.4rem 0 0.8rem;
  }

  summary {
    min-height: var(--kit-row);
    background: var(--ImGui_Selection);
    padding: 0 0.4rem;
    line-height: var(--kit-row);
  }

  .panel :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
