<script lang="ts">
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { ApiError } from '$lib/api'
  import { openTool, report } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { CutscenePicture } from '../../../bindings/ed-cutscene/viewport'
  import { usePlayer } from '../ui/player.svelte'
  import { run, useCutscenes } from '../ui/shared.svelte'
  import { display, quick as toggles } from './display'
  import { connect, invalidation } from './live.svelte'

  const cutscenes = useCutscenes()
  const { api, view } = cutscenes
  const scene = editorViewport<CutscenePicture>({
    api,
    open: () => api.startTask('cutscene/viewport/open', view.view).done,
    draw: (viewport, reload) => api.startTask('cutscene/viewport/sync', { viewport, reload }).done,
    outdated: invalidation(api.id, () => view.view),
    beforeRelease: (viewport) => api.startTask('cutscene/viewport/finish', viewport).done.then(() => {}, reportRelease),
  })
  function reportRelease(reason: unknown) {
    // A closed project already released its lease. Edits rejected on a live project still matter.
    if (!['Cancelled', 'NotFound', 'NotLoaded'].includes(ApiError.from(reason).code)) report(reason)
  }
  const options = display()
  usePlayer(cutscenes, options.settings)
  let visible = $state(false)
  const live = connect(
    api,
    () => cutscenes.clock,
    scene,
    () => visible,
  )
  const info = $derived(live.active?.overlay)
  // The presenter can still have the previous camera mode at the same frame.
  const cannotFrame = $derived(
    !live.active || live.active.picture.cut === null || options.checked('CutsceneEditor_Look_Through_Camera'),
  )
  function frame() {
    if (live.active && !cannotFrame) run(live.active.choose({ kind: 'Frame' }))
  }
  const first = (): MenuItem[] => [
    ...options.menu(),
    {
      label: t('VIEWPORT_Editor_Frame_All'),
      icon: 'Crosshairs',
      disabled: cannotFrame,
      onselect: frame,
    },
    '-',
    { label: t('CUTSCENE_FiltersTool_Header'), icon: 'Filter', onselect: () => openTool('cutscene/filters') },
    {
      label: t('CUTSCENE_ToolWindow_View_Toggle_Character_Preview'),
      onselect: () => openTool('cutscene/character-preview'),
    },
    { label: t('MODEL_Editor_Viewport_Refresh'), icon: 'Refresh', onselect: scene.refresh },
  ]
  const color = ([r, g, b, a]: number[]) =>
    'rgba(' + [Math.round(r! * 255), Math.round(g! * 255), Math.round(b! * 255), a].join(',') + ')'
</script>

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />
  {:else}<EmptyState title={t('VIEWPORT_Editor_Loading')} />{/if}
{:else}
  {#key scene.id}
    <Viewport
      viewport={scene.id}
      menus={{ first, settings: () => controlMenu('cutscene') }}
      onended={scene.reopen}
      onvisibility={(shown) => void (visible = shown)}
    >
      {#snippet quick()}
        <IconButton plain icon="Expand" label={t('VIEWPORT_Editor_Frame_All')} disabled={cannotFrame} onclick={frame} />
        {#each toggles as [key, label, icon, tip] (key)}
          <IconButton
            plain
            {icon}
            label={t(label)}
            tip={t(tip ?? label + '_TT')}
            pressed={options.checked(key)}
            disabled={options.disabled(key)}
            onclick={() => options.toggle(key)}
          />
        {/each}
      {/snippet}
      {#snippet lines()}
        {#if info?.camera}<p>{info.camera}</p>{/if}
        {#if scene.picture?.picking}<p>{t('CUTSCENE_Place_Picking')}</p>{/if}
        {#if info?.warning}<p class="warning">{info.warning}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if info?.fade}<div class="fade" style:background={color(info.fade)}></div>{/if}
        {#if info?.subtitles.length}
          <div class="captions">
            {#each info.subtitles as line, i (i)}<div>{line}</div>{/each}
          </div>
        {/if}
        {#if scene.error}<ErrorPanel compact error={scene.error} onretry={scene.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .warning {
    max-width: 30em;
    overflow-wrap: anywhere;
    color: var(--kit-warning);
  }
  .fade,
  .captions {
    position: absolute;
    pointer-events: none;
  }
  .fade {
    inset: 0;
  }
  .captions {
    bottom: 42px;
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    max-width: 70%;
    padding: 6px 12px;
    background: rgb(0 0 0 / 55%);
    border-radius: 4px;
    text-align: center;
    color: white;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 1.25rem;
    line-height: 1.35;
    font-weight: 600;
    text-shadow:
      0 1px 3px #000,
      0 0 4px #000;
  }
</style>
