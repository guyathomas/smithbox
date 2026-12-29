<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { mountTransport } from '$lib/preview/animation.svelte'
  import { liveSettings } from '$lib/settings'
  import { openTool } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { FacePicture, FaceCameraAction } from '../../../bindings/ed-facegen/viewport'
  import { run } from '../ui/shared.svelte'
  import { angles, bodies, l, mountPreview, redraw } from './preview.svelte'
  import Speed from './Speed.svelte'

  const api = useProject()
  const settings = liveSettings()
  const scene = editorViewport<FacePicture>({
    api,
    open: () => api.startTask('facegen/viewport/open', null).done,
    draw: (viewport, reload) => api.startTask('facegen/viewport/sync', { viewport, reload }).done,
    outdated: redraw(api.id),
  })
  const current = mountPreview(
    api,
    () => scene.id,
    () => scene.picture,
  )
  const preview = $derived(current.active)
  const shown = $derived(scene.picture)
  const camera = $derived(preview?.camera)
  mountTransport(
    api,
    () => scene.id,
    () => scene.picture,
  )

  function send(action: FaceCameraAction) {
    void preview?.send(action)
  }
  const bodiesMenu = (): MenuItem[] =>
    bodies.map((key, i) => ({
      label: l('Menu_Body_' + key),
      tip: l('Menu_Body_' + key + '_TT'),
      checked: (settings.value?.FaceGenEditor_Body ?? 0) === i,
      onselect: () => run(settings.change({ FaceGenEditor_Body: i })),
    }))
  function first(): MenuItem[] {
    return [
      {
        label: l('Menu_Frame_Face'),
        tip: l('Viewport_Frame_Face_TT'),
        icon: 'User',
        onselect: () => send({ kind: 'FrameFace' }),
      },
      {
        label: l('Menu_Frame_Body'),
        tip: l('Viewport_Frame_Body_TT'),
        icon: 'Male',
        onselect: () => send({ kind: 'FrameBody' }),
      },
      {
        label: l('Camera_Angle'),
        items: angles.map(([angle, icon]) => ({
          label: l('Camera_' + angle),
          icon,
          tip: l('Viewport_Camera_Angle_TT', l('Camera_' + angle)),
          onselect: () => send({ kind: 'Angle', angle }),
        })),
      },
      '-',
      {
        label: l('Camera_Turntable'),
        tip: l('Camera_Turntable_TT'),
        checked: camera?.playing ?? false,
        onselect: () => send({ kind: 'Spin', playing: !camera?.playing }),
      },
      { fields: speed },
      {
        label: l('Menu_Apply_Shape'),
        tip: l('Menu_Apply_Shape_TT'),
        checked: settings.value?.FaceGenEditor_Apply_Shape ?? true,
        onselect: () =>
          run(settings.change({ FaceGenEditor_Apply_Shape: !(settings.value?.FaceGenEditor_Apply_Shape ?? true) })),
      },
      { label: l('Menu_Body'), tip: l('Menu_Body_TT'), items: bodiesMenu() },
      '-',
      { label: l('Tool_Viewport_Filters'), onselect: () => openTool('facegen/filters') },
      { label: t('MODEL_CharacterPreview_Header'), onselect: () => openTool('facegen/character-preview') },
      { label: l('Tool_Animation_Browser'), onselect: () => openTool('facegen/animations') },
    ]
  }
</script>

{#snippet speed()}
  {#if preview}<Speed {preview} />{/if}
{/snippet}

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />{:else}<EmptyState
      title={t('VIEWPORT_Editor_Loading')}
    />{/if}
{:else}
  {#key scene.id}
    <Viewport viewport={scene.id} menus={{ first, settings: () => controlMenu('facegen') }} onended={scene.reopen}>
      {#snippet quick()}
        <IconButton
          plain
          icon="User"
          label={l('Menu_Frame_Face')}
          tip={l('Viewport_Frame_Face_TT')}
          onclick={() => send({ kind: 'FrameFace' })}
        />
        <IconButton
          plain
          icon="Male"
          label={l('Menu_Frame_Body')}
          tip={l('Viewport_Frame_Body_TT')}
          onclick={() => send({ kind: 'FrameBody' })}
        />
        {#each angles as [angle, icon] (angle)}
          <IconButton
            plain
            {icon}
            label={l('Camera_' + angle)}
            tip={l('Viewport_Camera_Angle_TT', l('Camera_' + angle))}
            onclick={() => send({ kind: 'Angle', angle })}
          />
        {/each}
        <IconButton
          plain
          icon="Sliders"
          label={l('Tool_Viewport_Filters')}
          onclick={() => openTool('facegen/filters')}
        />
      {/snippet}
      {#snippet lines()}
        {#if shown?.selected != null}
          <p>{l(shown.female ? 'Menu_Body_Female' : 'Menu_Body_Male')}</p>
          {#if shown.warnings.length}<p class="warning">{shown.warnings.join(' · ')}</p>{/if}
        {/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel compact error={scene.error} onretry={scene.refresh} />
        {:else if preview?.error}<ErrorPanel compact error={preview.error} onretry={() => preview?.send()} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .warning {
    max-width: 30rem;
    color: var(--kit-warning);
    overflow-wrap: anywhere;
  }
</style>
