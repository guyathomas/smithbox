<!-- The model of a view in 3D (`ModelViewportView.cs`, `ModelViewportFilters.cs`). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, IconButton, EmptyState, t, type IconName, type MenuItem } from '$lib/kit'
  import { defineMenus, defineShortcuts, settingsOf, useView } from '$lib/shell'
  import type { PictureInfo } from '$lib/viewport/canvas'
  import { Viewport, type EditorMenus } from '$lib/viewport/panels'
  import type { ModelViewportState } from '../../../bindings/ed-model/scene'
  import { isOf, run, sharedOf } from '../ui/shared.svelte'
  import { inViewport } from './actions'
  import { placeOf } from './labels'

  const api = useProject()
  const view = useView()
  const shared = sharedOf(api.id)
  const settings = settingsOf([
    'ModelEditor_DisplayDummies',
    'ModelEditor_DisplayDummyLabels',
    'ModelEditor_DisplayNodes',
    'ModelEditor_DisplayNodeLabels',
    'ModelEditor_Labels_Selected_Only',
    'ModelEditor_LabelScale',
    'Viewport_Dummy_Polygon_Base_Color',
    'Viewport_Bone_Marker_Base_Color',
  ])
  const values = $derived(settings.values)

  let viewport = $state<number>()
  let failure = $state.raw<unknown>()
  let isGone = false
  const close = (id: number) => run(api.startTask('model/viewport/close', { viewport: id }).done)

  async function open() {
    failure = undefined
    try {
      const id = await api.startTask('model/viewport/open', { view: view.view }).done
      // The panel was closed meanwhile
      if (isGone) return close(id)
      viewport = shared.viewports[view.view] = id
    } catch (error) {
      failure = error
    }
  }
  function forget() {
    if (viewport !== undefined && shared.viewports[view.view] === viewport) delete shared.viewports[view.view]
    viewport = undefined
  }
  onMount(() => {
    void open()
    return () => {
      isGone = true
      const id = viewport
      forget()
      if (id !== undefined) close(id)
    }
  })

  const shown = resource<ModelViewportState | null>(async () =>
    viewport === undefined ? null : api.call('model/viewport/state', { viewport }),
  )
  async function show(change: Partial<ModelViewportState>) {
    if (viewport === undefined || !shown.value) return
    await api.call('model/viewport/show', { viewport, shown: { ...shown.value, ...change } })
    await shown.refresh()
  }

  const hasDummyLabels = $derived(!!values.ModelEditor_DisplayDummyLabels && !!values.ModelEditor_DisplayDummies)
  const hasNodeLabels = $derived(!!values.ModelEditor_DisplayNodeLabels && !!values.ModelEditor_DisplayNodes)
  const labels = resource(
    async () => (hasDummyLabels || hasNodeLabels ? api.call('model/viewport/labels', { view: view.view }) : []),
    {
      outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const seenLabels = $derived(
    (labels.value ?? []).filter(
      ({ isDummy, isSelected }) =>
        (isDummy ? hasDummyLabels : hasNodeLabels) && (isSelected || !values.ModelEditor_Labels_Selected_Only),
    ),
  )
  const color = (rgb: { X: number; Y: number; Z: number } | undefined) =>
    rgb ? `rgb(${[rgb.X, rgb.Y, rgb.Z].map((part) => Math.round(part * 255)).join(' ')})` : undefined
  const colors = $derived({
    dummy: color(values.Viewport_Dummy_Polygon_Base_Color),
    node: color(values.Viewport_Bone_Marker_Base_Color),
  })

  type Flag =
    | 'ModelEditor_DisplayDummies'
    | 'ModelEditor_DisplayDummyLabels'
    | 'ModelEditor_DisplayNodes'
    | 'ModelEditor_DisplayNodeLabels'
    | 'ModelEditor_Labels_Selected_Only'
  const flag = (key: Flag, text: string, tip = `${text}_TT`): MenuItem => ({
    label: t(text),
    tip: t(tip),
    checked: values[key] ?? false,
    onselect: () => settings.set({ [key]: !values[key] }),
  })
  const kind = (key: keyof ModelViewportState, text: string): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: shown.value?.[key] ?? true,
    onselect: () => run(show({ [key]: !shown.value?.[key] })),
  })
  const actions = $derived(inViewport(api, viewport))
  const menus: EditorMenus = {
    filters: () => [
      {
        label: t('MODEL_Framework_Filters_Header'),
        items: [
          kind('meshes', 'MODEL_Framework_Filter_Mesh'),
          flag('ModelEditor_DisplayDummies', 'MODEL_Framework_Filter_DummyPoly'),
          flag('ModelEditor_DisplayDummyLabels', 'MODEL_Framework_Filter_DummyPoly_Labels'),
          flag('ModelEditor_DisplayNodes', 'MODEL_Framework_Filter_Bone'),
          flag('ModelEditor_DisplayNodeLabels', 'MODEL_Framework_Filter_Bone_Labels'),
          kind('collision', 'MODEL_Framework_Filter_Collision'),
          '-',
          flag('ModelEditor_Labels_Selected_Only', 'MODEL_Framework_Filter_Labels_Selected_Only'),
        ],
      },
    ],
  }

  defineShortcuts([
    { id: 'Frame', context: 'model', run: () => actions.frame() },
    { id: 'Pull', context: 'model', run: () => actions.pull() },
  ])
  defineMenus({ editor: 'model', edit: () => ['-', ...actions.items()] })
</script>

{#snippet toggle(icon: IconName, text: string, pressed: boolean, onclick: () => void)}
  <IconButton {icon} label={t(text)} tip={t(`${text}_TT`)} {pressed} plain {onclick} />
{/snippet}
{#snippet quick()}
  {@render toggle('Cube', 'MODEL_Framework_Filter_Mesh', shown.value?.meshes ?? true, () =>
    run(show({ meshes: !shown.value?.meshes })),
  )}
  {@render toggle('Star', 'MODEL_Framework_Filter_DummyPoly', values.ModelEditor_DisplayDummies ?? true, () =>
    settings.set({ ModelEditor_DisplayDummies: !values.ModelEditor_DisplayDummies }),
  )}
  {@render toggle('Sun', 'MODEL_Framework_Filter_Bone', values.ModelEditor_DisplayNodes ?? true, () =>
    settings.set({ ModelEditor_DisplayNodes: !values.ModelEditor_DisplayNodes }),
  )}
  {@render toggle('SocialHome', 'MODEL_Framework_Filter_Collision', shown.value?.collision ?? true, () =>
    run(show({ collision: !shown.value?.collision })),
  )}
{/snippet}

{#if failure}
  <ErrorPanel error={failure} onretry={() => void open()} />
{:else if viewport === undefined}
  <EmptyState title={t('KIT_Loading')} />
{:else}
  <!-- It ends with its graphics card. Another can be there -->
  <Viewport
    {viewport}
    {menus}
    {quick}
    onended={() => {
      forget()
      void open()
    }}
  >
    {#snippet children(picture: PictureInfo)}
      <div class="labels" style:font-size="{values.ModelEditor_LabelScale ?? 1}em">
        {#each seenLabels as { object, isDummy, text, at } (object)}
          {const place = $derived(placeOf(at, picture))}
          {#if place}
            <span
              style:left="{place.left * 100}%"
              style:top="{place.top * 100}%"
              style:color={isDummy ? colors.dummy : colors.node}
            >
              {text}
            </span>
          {/if}
        {/each}
      </div>
    {/snippet}
  </Viewport>
{/if}

<style>
  .labels {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }

  span {
    position: absolute;
    translate: 6px -6px;
    text-shadow: 1px 1px 0 #000;
    white-space: nowrap;
  }
</style>
