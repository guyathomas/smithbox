<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { Button, Checkbox, RangeField, Section, Select, t } from '$lib/kit'
  import type { BrushMode, BrushOptions, Hover, Mode } from '../../../bindings/ed-maptools/nav'
  import { useMaps } from '../../map/ui/shared.svelte'
  import { c, point, tip, type Panel } from './state.svelte'
  const { page, send, update }: Panel = $props()
  const { api, view } = useMaps()
  const modes: BrushMode[] = ['Raise', 'Lower', 'Drag', 'Smooth']
  const keys = resource(() => callApp('settings/keybinds'), { outdated: (e) => e.kind === 'settings-changed' })
  const picking = $derived(
    keys.value?.mouse
      .find((m) => m.id === 'Viewport_Picking_Action')
      ?.bindings.map((b) => b.text)
      .join(' / ') ?? '…',
  )
  const shortcuts = $derived(
    modes.map(
      (mode) =>
        keys.value?.keys
          .find((k) => k.id === 'MapEditor_NavigationEditor_' + mode)
          ?.bindings.map((b) => b.text)
          .join(' / ') ?? '…',
    ),
  )
  type Tool = Extract<Mode, 'Brush' | 'FaceAdd' | 'FaceRemove'>
  const labels: Record<Tool, string> = { Brush: 'Brush', FaceAdd: 'Add_Face', FaceRemove: 'Remove_Face' }
  const tools = $derived<readonly Tool[]>(page.game === 'Ngp' ? ['Brush'] : ['Brush', 'FaceAdd', 'FaceRemove'])
  const active = $derived(tools.find((v) => v === page.display.mode))
  let wanted = $state<Tool>('Brush')
  const tool = $derived(active ?? wanted)
  const brush = $derived(page.display.brush)
  const pending = $derived(page.pending)
  const prefix = $derived(page.game === 'Havok' ? '' : page.game + '_')
  const corners = $derived(page.triangle?.corners ?? [])
  let hover = $state.raw<Hover | null>(null)
  const item = $derived(hover ? page.items[hover.entry] : undefined)
  const change = (patch: Partial<BrushOptions>) => update({ brush: { ...brush, ...patch } })
  function pick(value: Tool) {
    wanted = value
    if (active) return update({ mode: value })
  }
  $effect(() => {
    if (active) wanted = active
  })
  // Cursor coordinates change without document or selection events.
  $effect(() => {
    const id = view.view
    hover = null
    if (!active) return
    let cancelled = false
    let timer: ReturnType<typeof setTimeout>
    async function refresh() {
      try {
        const value = await api.call('map/navigation/hover', { view: id })
        if (!cancelled) hover = value
      } catch {
        // Closing the view stops the gesture and this component.
        if (!cancelled) hover = null
      }
      if (!cancelled) timer = setTimeout(refresh, 120)
    }
    void refresh()
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  })
</script>

<Section title={c('Edit_Actions_Header')} tip={tip('Edit_Actions_Header')}>
  <div class="actions">
    <Button
      primary={!active}
      tip={tip(active ? 'Edit_Stop' : 'Edit_Start')}
      onclick={() => update({ mode: active ? 'Off' : tool, shown: true })}
    >
      {c(active ? 'Edit_Stop' : 'Edit_Start')}
    </Button>
    <Button
      primary={!!pending.length}
      disabled={!pending.length}
      tip={tip(prefix + 'Edit_Commit') ?? tip('Edit_Commit')}
      onclick={() => send({ kind: 'CommitBrush' })}
    >
      {c('Edit_Commit')}
    </Button>
    <Button disabled={!pending.length} tip={tip('Edit_Discard')} onclick={() => send({ kind: 'DiscardBrush' })}>
      {c('Edit_Discard')}
    </Button>
  </div>
  {#if tools.length > 1}
    <Select
      label={c('Edit_Tool_Header')}
      tip={tip('Edit_Tool_Header')}
      value={tool}
      options={tools.map((value) => ({ value, label: c('Edit_Tool_' + labels[value]) }))}
      onselect={(v) => pick(v as Tool)}
    />
  {/if}
</Section>
{#if tool === 'Brush'}
  <Section title={c('Edit_Brush_Header')} tip={tip('Edit_Brush_Header')}>
    <Select
      label={c('Edit_Brush_Header')}
      value={brush.mode}
      options={modes.map((value) => ({ value, label: t('MAP_CollisionEditor_Brush_Mode_' + value) }))}
      onselect={(v) => change({ mode: v as BrushMode })}
    />
    {#each [['radius', 'Radius', 0.01], ['step', 'Step', 0.001], ['interval', 'Brush_Interval', 0.01]] as [key, name, min]}
      {#if key === 'radius' || (key === 'step' && (brush.mode === 'Raise' || brush.mode === 'Lower')) || (key === 'interval' && brush.mode !== 'Drag')}
        <div class="line" title={tip('Edit_' + name + '_Input')}>
          <span>{c('Edit_' + name + '_Header')}</span>
          <RangeField
            bare
            label={c('Edit_' + name + '_Header')}
            range={{ min: Number(min), step: 0.01 }}
            value={Number(brush[key as keyof BrushOptions])}
            onchange={(value) => change({ [key!]: value })}
          />
          <span>{key === 'interval' ? 's' : 'm'}</span>
        </div>
      {/if}
    {/each}
    {#if brush.mode === 'Smooth'}
      <div class="line" title={tip('Edit_Smooth_Strength_Header')}>
        <span>{c('Edit_Smooth_Strength_Header')}</span>
        <RangeField
          bare
          label={c('Edit_Smooth_Strength_Header')}
          range={{ min: 1, max: 100, perUnit: 1 }}
          value={Math.round(brush.strength * 100)}
          onchange={(v) => change({ strength: v / 100 })}
        />
        <span>%</span>
      </div>
    {/if}
    <div class="line">
      <span>{c('Edit_Cursor_Opacity_Header')}</span>
      <RangeField
        bare
        label={c('Edit_Cursor_Opacity_Header')}
        range={{ min: 0, max: 100, perUnit: 1 }}
        value={brush.opacity}
        onchange={(opacity) => change({ opacity })}
      />
      <span>%</span>
    </div>
  </Section>
  <Section title={c('Edit_Link_Header')} tip={tip(prefix + 'Edit_Link_Header') ?? tip('Edit_Link_Header')}>
    <Checkbox
      checked={brush.neighbours}
      tip={tip(prefix + 'Edit_Link_Neighbours') ?? tip('Edit_Link_Neighbours')}
      onchange={(neighbours) => change({ neighbours })}
    >
      {c('Edit_Link_Neighbours')}
    </Checkbox>
    {#if page.hasOSet}
      <Checkbox checked={brush.otherSet} tip={tip('Edit_Link_Other_Set')} onchange={(otherSet) => change({ otherSet })}>
        {c('Edit_Link_Other_Set')}
      </Checkbox>
      {#if brush.otherSet}
        <div class="line" title={tip('Edit_Link_Distance_Header')}>
          <span>{c('Edit_Link_Distance_Header')}</span>
          <RangeField
            bare
            value={brush.linkDistance}
            label={c('Edit_Link_Distance_Header')}
            range={{ min: 0, step: 0.01 }}
            onchange={(linkDistance) => change({ linkDistance })}
          />
          <span>m</span>
        </div>
      {/if}
    {/if}
  </Section>
  <Section title={c('Edit_Cursor_Header')} tip={tip('Edit_Cursor_Header')}>
    {#if !active}
      <p>{c('Edit_Cursor_Inactive')}</p>
    {:else if hover && item}
      <p>
        {page.game === 'Havok'
          ? c('Edit_Cursor_File', item.label, item.nameId, item.model)
          : page.game === 'Nvm'
            ? c('Nvm_Edit_Cursor_Room', item.file, item.label)
            : c('Ngp_Edit_Cursor_Mesh', item.entry, item.label)}
      </p>
      <p>{c('Edit_Cursor_Point', point(hover.position))}</p>
      <p>{c('Edit_Cursor_Moves', hover.vertices, hover.meshes, brush.radius)}</p>
    {:else}
      <p>{c('Edit_Cursor_None')}</p>
    {/if}
  </Section>
{:else if tool === 'FaceAdd'}
  <Section title={c('Face_Snap_Header')} tip={tip('Face_Snap_Header')}>
    <div class="line">
      <span>{c('Face_Snap_Header')}</span>
      <RangeField
        bare
        label={c('Face_Snap_Header')}
        range={{ min: 0, step: 0.01 }}
        value={brush.snap}
        onchange={(snap) => change({ snap })}
      />
      <span>m</span>
    </div>
  </Section>
  <Section title={c('Face_Corners_Header')} tip={tip('Face_Corners_Header')}>
    {#if active}
      {#if page.triangle}<p>{c('Face_Target', page.items[page.triangle.entry]?.label)}</p>{/if}
      <p>{c('Face_Placed', corners.length)}</p>
      {#each corners as corner, i (i)}
        <p>
          {corner.vertex === null
            ? c('Face_Corner_New', i + 1, point(corner.position))
            : c('Face_Corner_Vertex', i + 1, corner.vertex, point(corner.position))}
        </p>
      {/each}
      <p>
        {hover
          ? hover.vertex === null
            ? c('Face_Hover_New')
            : c('Face_Hover_Vertex', hover.vertex)
          : c(corners.length ? 'Face_Hover_None' : 'Face_Hover_None_First')}
      </p>
      <div class="actions">
        <Button
          disabled={!corners.length}
          tip={tip('Face_Undo_Corner')}
          onclick={() => send({ kind: 'Topology', edit: { kind: 'Back' } })}
        >
          {c('Face_Undo_Corner')}
        </Button>
        <Button
          disabled={!corners.length}
          tip={tip('Face_Clear')}
          onclick={() => send({ kind: 'Topology', edit: { kind: 'Clear' } })}
        >
          {c('Face_Clear')}
        </Button>
      </div>
    {:else}
      <p>{c('Edit_Cursor_Inactive')}</p>
    {/if}
  </Section>
{:else}
  <Section title={c('Face_Remove_Header')} tip={tip('Face_Remove_Header')}>
    <p>
      {!active
        ? c('Edit_Cursor_Inactive')
        : hover && item
          ? c('Face_Remove_Hover', hover.face, item.label, hover.vertices)
          : c('Face_Remove_Hover_None')}
    </p>
  </Section>
{/if}
<Section title={c('Edit_Controls_Header')} tip={tip('Edit_Controls_Header')}>
  {#if tool === 'Brush'}
    <p>{c('Edit_Control_Brush', picking)}</p>
    <p>{c('Edit_Control_Modes', ...shortcuts)}</p>
  {:else}
    <p>{c(tool === 'FaceAdd' ? 'Face_Control_Click' : 'Face_Remove_Control_Click', picking)}</p>
  {/if}
</Section>
<Section title={c('Edit_Pending_Header')} tip={tip('Edit_Pending_Header')}>
  {#each pending as file, i (i)}
    <p class="accent">{c('Edit_Pending_File', file.name, file.moved)}</p>
  {:else}
    <p>{c('Edit_Pending_None')}</p>
  {/each}
</Section>
