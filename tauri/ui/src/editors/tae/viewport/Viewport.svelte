<script lang="ts">
  import { useProject } from '$lib/api'
  import { ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { openTool, useView } from '$lib/shell'
  import { editorViewport, Labels, Viewport, ViewportStatus } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { TaePicture } from '../../../bindings/ed-tae/viewport'
  import { filters } from './filters'
  import { mountTransport, invalidation } from './transport.svelte'

  const api = useProject()
  const view = useView()
  const scene = editorViewport<TaePicture>({
    api,
    open: () => api.startTask('tae/viewport/open', { view: view.view }).done,
    draw: (viewport, reload) => api.startTask('tae/viewport/sync', { viewport, reload }).done,
    outdated: invalidation(api.id, () => view.view),
  })
  const current = mountTransport(
    api,
    () => scene.id,
    () => scene.picture,
  )
  const active = $derived(current.active)
  const status = $derived(active?.status)
  const shown = $derived(scene.picture)
  const { settings, toggle, menu, quick: shortcuts } = filters()
  const meshes = () => active?.send({ kind: 'Meshes', visible: !(status?.meshes ?? true) })
  const frame = () => active?.send({ kind: 'Frame' })
  function show(): MenuItem[] {
    return [
      {
        label: t('MODEL_Framework_Filters_Header'),
        items: [
          {
            label: t('MODEL_Framework_Filter_Mesh'),
            tip: t('MODEL_Framework_Filter_Mesh_TT'),
            checked: status?.meshes ?? true,
            onselect: meshes,
          },
          ...menu(),
        ],
      },
    ]
  }
  function first(): MenuItem[] {
    return [
      { label: t('VIEWPORT_Editor_Frame_All'), icon: 'Expand', onselect: frame },
      { label: t('TAE_ComboBuilder_Header'), icon: 'ListOl', onselect: () => openTool('tae/combo') },
      { label: t('TAE_SimulationTool_Header'), onselect: () => openTool('tae/simulation') },
      { label: t('TAE_ToolWindow_View_Toggle_Character_Preview'), onselect: () => openTool('tae/character-preview') },
      { label: t('TAE_ToolWindow_View_Toggle_Mask_Toggler'), onselect: () => openTool('tae/masks') },
      { label: t('TAE_FiltersTool_Header'), onselect: () => openTool('tae/filters') },
      { label: t('MODEL_Editor_Viewport_Refresh'), icon: 'Refresh', onselect: scene.refresh },
    ]
  }
</script>

{#if scene.id === undefined}
  <ViewportStatus {scene} />
{:else}
  {#key scene.id}
    <Viewport
      settings={scene.settings}
      viewport={scene.id}
      menus={{ first, filters: show, settings: () => controlMenu('tae') }}
      onended={scene.reopen}
      onvisibility={(visible) => {
        if (!visible) active?.send({ kind: 'Silence' })
      }}
    >
      {#snippet quick()}
        <IconButton
          plain
          icon="Expand"
          label={t('VIEWPORT_Editor_Frame_All')}
          disabled={!shown?.loaded}
          onclick={frame}
        />
        <IconButton
          plain
          icon="Cube"
          label={t('MODEL_Framework_Filter_Mesh')}
          tip={t('MODEL_Framework_Filter_Mesh_TT')}
          pressed={status?.meshes ?? true}
          onclick={meshes}
        />
        {#each shortcuts as item (item.key)}
          <IconButton
            plain
            icon={item.icon}
            label={t(item.text)}
            tip={t(item.text + '_TT')}
            pressed={settings.values[item.key] ?? false}
            onclick={() => toggle(item.key)}
          />
        {/each}
        <IconButton plain icon="ListOl" label={t('TAE_ComboBuilder_Header')} onclick={() => openTool('tae/combo')} />
        <IconButton
          plain
          icon="Sliders"
          label={t('TAE_SimulationTool_Header')}
          onclick={() => openTool('tae/simulation')}
        />
      {/snippet}
      {#snippet lines()}
        {#if shown?.model}<p>
            {shown.model}{#if shown.animation}
              · {shown.animation}{/if}
          </p>{/if}
        {#if shown?.warning || status?.error}<p class="warning">{status?.error ?? shown?.warning}</p>{/if}
      {/snippet}
      {#snippet children(picture)}
        {#if status?.labels.length}
          <Labels
            {picture}
            labels={status.labels}
            scale={scene.settings.value?.ModelEditor_LabelScale ?? 1}
            colors={scene.settings.value}
          />
        {/if}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />
        {:else if active?.error}<ErrorPanel error={active.error} compact onretry={() => active?.poll()} />{/if}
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
