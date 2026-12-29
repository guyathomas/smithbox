<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { openTool } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { AnimationPicture } from '../../../bindings/ed-animation/viewport'
  import { run, sharedOf } from '../ui/shared.svelte'
  import Display from './Display.svelte'
  import { display, groups, toggles } from './display'
  import { invalidation, playback } from './playback.svelte'

  const api = useProject()
  const shared = sharedOf(api.id)
  const scene = editorViewport<AnimationPicture>({
    api,
    open: () => api.startTask('animation/viewport/open', null).done,
    draw: (viewport, reload) => api.startTask('animation/viewport/sync', { viewport, reload }).done,
    outdated: invalidation(api.id),
  })
  playback(api, shared, scene)
  const options = display()
  const shown = $derived(scene.picture)
  function frame() {
    if (scene.id !== undefined) run(api.call('animation/viewport/frame', scene.id))
  }
  function first(): MenuItem[] {
    return [
      {
        label: t('ANIM_Playback_Frame_Character'),
        icon: 'Crosshairs',
        tip: t('ANIM_Playback_Frame_Character_TT'),
        disabled: !shown?.loaded,
        onselect: frame,
      },
      {
        label: t('ANIM_Viewport_Display_Menu'),
        items: [
          { label: t(groups[0]), items: [{ fields: mesh }] },
          { label: t(groups[1]), items: [{ fields: skeleton }] },
          { label: t(groups[2]), items: [{ fields: root }] },
          { label: t(groups[3]), tip: t('ANIM_Compare_Menu_TT'), items: [{ fields: compare }] },
        ],
      },
      { label: t('ANIM_Tool_Configuration'), icon: 'Sliders', onselect: () => openTool('animation/configuration') },
      { label: t('ANIM_Tool_Character_Preview'), onselect: () => openTool('animation/character-preview') },
      { label: t('MODEL_Editor_Viewport_Refresh'), icon: 'Refresh', onselect: scene.refresh },
    ]
  }
</script>

{#snippet mesh()}<Display group={groups[0]} {options} />{/snippet}
{#snippet skeleton()}<Display group={groups[1]} {options} />{/snippet}
{#snippet root()}<Display group={groups[2]} {options} />{/snippet}
{#snippet compare()}<Display group={groups[3]} {options} missing={shown?.comparisonMissing ?? false} />{/snippet}

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />
  {:else}<EmptyState title={t('VIEWPORT_Editor_Loading')} />{/if}
{:else}
  {#key scene.id}
    <Viewport viewport={scene.id} menus={{ first, settings: () => controlMenu('animation') }} onended={scene.reopen}>
      {#snippet quick()}
        <IconButton
          plain
          icon="Cube"
          label={t('ANIM_Config_Mesh_Header')}
          tip={t('ANIM_Viewport_Mesh_Toggle_TT')}
          pressed={options.mesh}
          onclick={() => options.toggleMesh()}
        />
        {#each toggles as [key, label, tip, icon] (key)}
          <IconButton
            plain
            {icon}
            label={t(label)}
            tip={t(tip)}
            pressed={options.checked(key)}
            disabled={options.disabled(key)}
            onclick={() => options.toggle(key)}
          />
        {/each}
        <IconButton
          plain
          icon="Crosshairs"
          label={t('ANIM_Playback_Frame_Character')}
          tip={t('ANIM_Playback_Frame_Character_TT')}
          disabled={!shown?.loaded}
          onclick={frame}
        />
        <IconButton
          plain
          icon="Sliders"
          label={t('ANIM_Tool_Configuration')}
          onclick={() => openTool('animation/configuration')}
        />
      {/snippet}
      {#snippet lines()}
        {#if shown?.model}<p>{shown.model}</p>{/if}
        {#if shown?.warning}<p class="warning">{shown.warning}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .warning {
    max-width: 27em;
    color: var(--kit-warning);
    overflow-wrap: anywhere;
  }
</style>
