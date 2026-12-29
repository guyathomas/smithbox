<script lang="ts">
  import Measure from '$lib/collision/Measure.svelte'
  import { Button, Checkbox, Section, Select } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import MaterialPicker from '$lib/collision/MaterialPicker.svelte'
  import { collisionSurfaces } from '$lib/collision/materials.svelte'
  import { t, hasText } from '$lib/kit'
  import type { Snippet } from 'svelte'
  import { useBindings } from './bindings.svelte'
  type Surface = { material: number; color: [number, number, number]; count: number }
  type Face = {
    body: number
    triangle: number
    material: number
    original: number
    channels?: number[]
    part?: string
    file?: string
    object?: number
  }
  type Props = {
    layerLabel: string
    mode: string
    hidden: number[]
    overlay: boolean
    opacity: number
    visible: boolean
    editable?: boolean
    materials: Surface[]
    face: Face | null
    update: (patch: {
      mode?: 'Off' | 'Select' | 'Paint' | 'Pick'
      hidden?: number[]
      overlay?: boolean
      opacity?: number
    }) => void
    assign: (material: number) => void
    clear: () => void
    frame?: () => void
    cursor: Snippet
  }
  const {
    layerLabel,
    mode: chosen,
    hidden: excluded,
    overlay,
    opacity,
    visible,
    editable = true,
    materials,
    face,
    update,
    assign,
    clear,
    frame,
    cursor,
  }: Props = $props()
  const c = (id: string, ...args: unknown[]) => t('MAP_CollisionEditor_' + id, ...args)
  const tip = (id: string) => (hasText('MAP_CollisionEditor_' + id + '_TT') ? c(id + '_TT') : undefined)
  const keys = useBindings()
  const names = collisionSurfaces()
  const modes = ['Select', 'Paint', 'Pick'] as const
  type Mode = (typeof modes)[number]
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Paint_Material',
    'MapEditor_CollisionEditor_Paint_Radius',
    'MapEditor_CollisionEditor_Paint_Facing_Limit',
    'MapEditor_CollisionEditor_Show_Controls',
    'MapEditor_CollisionEditor_Show_Paint_Material',
    'MapEditor_CollisionEditor_Show_Material_Legend',
  ])
  const config = $derived(prefs.values)
  const active = $derived(modes.find((mode) => mode === chosen))
  let wanted = $state<Mode>('Select')
  const mode = $derived(active ?? wanted)
  const choices = $derived(
    modes.map((value) => ({
      value,
      label: c('Material_Mode_' + value) + ' (' + keys.shortcut(value + '_Material') + ')',
    })),
  )
  const controls = $derived(config.MapEditor_CollisionEditor_Show_Controls ?? true)
  const legend = $derived(config.MapEditor_CollisionEditor_Show_Material_Legend ?? true)
  const picker = $derived(config.MapEditor_CollisionEditor_Show_Paint_Material ?? true)
  const material = $derived(config.MapEditor_CollisionEditor_Paint_Material ?? 1)
  const radius = $derived(config.MapEditor_CollisionEditor_Paint_Radius ?? 0)
  const paintColor = $derived(materials.find((s) => s.material === material)?.color)
  const hidden = $derived(new Set(excluded))

  $effect(() => {
    if (active) wanted = active
  })
  function choose(next: Mode) {
    wanted = next
    if (active) return update({ mode: next })
  }
  function paint(value: number) {
    prefs.set({ MapEditor_CollisionEditor_Paint_Material: Math.min(2147483647, value) })
    return choose('Paint')
  }
  function show(id: number, show: boolean) {
    const next = new Set(hidden)
    if (show) next.delete(id)
    else next.add(id)
    return update({ hidden: [...next] })
  }
</script>

<div class="actions">
  <Select
    label={c('Tab_Material')}
    options={choices}
    value={mode}
    onselect={(value) => choose(value as Mode)}
    tip={tip('Material_Mode_Input')}
  />
  <Button
    disabled={!editable}
    tip={tip(active ? 'Material_Stop' : 'Material_Start')}
    onclick={() => update({ mode: active ? 'Off' : mode })}
  >
    {c(active ? 'Material_Stop' : 'Material_Start')}
  </Button>
</div>
<Section
  title={c('Controls_Header')}
  tip={tip('Controls_Header')}
  bind:open={() => controls, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Controls: open })}
>
  {#if controls}
    <p>
      {!active
        ? c('Mode_None')
        : mode === 'Select'
          ? c('Mode_Material_Select', layerLabel, keys.pick)
          : c('Mode_Material', layerLabel, keys.pick, c('Material_Mode_' + mode), names.describe(material))}
    </p>
    <p>
      {c(
        'Material_Control_Modes',
        keys.shortcut('Paint_Material'),
        keys.shortcut('Pick_Material'),
        keys.shortcut('Select_Material'),
      )}
    </p>
  {/if}
</Section>
{#if mode === 'Select' || face}
  <Section title={c('Material_Selected_Header')} tip={tip('Material_Selected_Header')}>
    {#if face}
      {#if frame}<Button plain onclick={frame}>{c('Cursor_File', face.file, face.part)}</Button>{/if}
      <p>{c('Material_Cursor_Face', face.triangle, face.body)}</p>
      {#if face.material !== face.original}<p class="warning">
          {c('Material_Cursor_Repainted', names.describe(face.original))}
        </p>{/if}
      {#key [face.file, face.object, face.body, face.triangle].join('/')}
        <MaterialPicker value={face.material} materials={face.channels} onchange={(material) => assign(material)} />
      {/key}
      <div class="actions">
        <Button
          disabled={face.material === face.original}
          tip={tip('Material_Selected_Revert')}
          onclick={() => assign(face!.original)}
        >
          {c('Material_Selected_Revert')}
        </Button>
        <Button tip={tip('Material_Selected_Use')} onclick={() => paint(face!.material)}>
          {c('Material_Selected_Use')}
        </Button>
        <Button tip={tip('Material_Selected_Clear')} onclick={clear}>
          {c('Material_Selected_Clear')}
        </Button>
      </div>
    {:else}
      <p>{c(active ? 'Material_Selected_None' : 'Material_Selected_Inactive')}</p>
    {/if}
  </Section>
{/if}
<Section
  title={c('Material_Paint_Header')}
  tip={tip('Material_Paint_Header')}
  bind:open={() => picker, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Paint_Material: open })}
>
  {#if picker}
    {#if paintColor}
      <p>
        <span class="surface" style:background={'rgb(' + paintColor.join(',') + ')'}></span>
        {c('Material_Paint_Colour')}
      </p>
    {/if}
    <MaterialPicker value={material} onchange={paint} />
    <Measure
      label={c('Radius_Header')}
      value={radius}
      range={{ min: 0, step: 0.25 }}
      onchange={(value) => prefs.set({ MapEditor_CollisionEditor_Paint_Radius: value })}
    />
    {#if radius > 0}
      <Measure
        label={c('Material_Facing_Header') + ' (°)'}
        value={config.MapEditor_CollisionEditor_Paint_Facing_Limit ?? 180}
        range={{ min: 0, max: 180, step: 1 }}
        onchange={(value) => prefs.set({ MapEditor_CollisionEditor_Paint_Facing_Limit: value })}
      />
    {/if}
  {/if}
</Section>
{@render cursor()}
<Section title={c('Material_Overlay_Header')} tip={tip('Material_Overlay_Header')}>
  <Checkbox checked={overlay} onchange={(overlay) => update({ overlay })} tip={tip('Material_Overlay_Toggle')}>
    {c('Material_Overlay_Toggle')}
  </Checkbox>
  {#if overlay}
    <Measure
      label={c('Material_Overlay_Header') + ' (%)'}
      value={opacity}
      range={{ min: 5, max: 100, step: 1 }}
      onchange={(opacity) => update({ opacity })}
    />
  {/if}
</Section>
{#if overlay}
  <Section
    title={c('Material_Legend_Header')}
    tip={tip('Material_Legend_Header')}
    bind:open={() => legend, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Material_Legend: open })}
  >
    {#if legend}
      {#if !visible}<p>{c('Material_Legend_Layer_Hidden')}</p>
      {:else if !materials.length}<p>{c('Material_Legend_None')}</p>
      {:else}
        <Button disabled={!hidden.size} onclick={() => update({ hidden: [] })} tip={tip('Material_Legend_Show_All')}>
          {c('Material_Legend_Show_All')}
        </Button>
        <div class="items">
          {#each materials as surface (surface.material)}
            {const name = $derived(names.describe(surface.material))}
            <div class="entry">
              <Checkbox
                label={name}
                checked={!hidden.has(surface.material)}
                onchange={(on) => show(surface.material, on)}
              />
              <Button plain onclick={() => paint(surface.material)} tip={tip('Material_Selected_Use')}>
                <span class="surface" style:background={'rgb(' + surface.color.join(',') + ')'}></span>
                {c('Material_Legend_Entry', name, surface.count)}
              </Button>
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .entry {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.15rem;
  }
  .entry :global(button) {
    text-align: left;
    justify-content: start;
    white-space: normal;
  }
</style>
