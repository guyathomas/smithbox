<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Section, Select, TextField, t } from '$lib/kit'
  import Measure from '$lib/collision/Measure.svelte'
  import MaterialPicker from '$lib/collision/MaterialPicker.svelte'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import PointShape from '../point-shape/PointShape.svelte'
  import { c, label, tip, type Panel } from './state.svelte'
  import type { Created, CreatePreview, CreationShape, PreviewRequest } from '../../../bindings/ed-maptools/collision'
  import { creationSettings } from './create-settings.svelte'
  import Fall from './Fall.svelte'
  import FlverMeshes from './FlverMeshes.svelte'
  import CreatePreviewPanel from './CreatePreview.svelte'
  type Kind = CreationShape['kind']
  const {
    page,
    send,
    submit,
    created,
  }: Pick<Panel, 'page' | 'send'> & {
    submit: (plan: CreatePreview) => Promise<void>
    created: Created | undefined
  } = $props()
  const { api, view } = useMaps()
  const prefs = creationSettings()
  const cfg = $derived(prefs.config)
  const map = $derived(page.maps.find((m) => m.selected))
  const id = $derived(map?.id)
  const target = $derived(id === undefined ? undefined : { view: view.view, map: id })
  const inventory = resource(
    async () => {
      const version = page.version
      const current = target
      const handoff = created?.object ?? null
      if (!current) return
      return { version, current, info: await api.call('map/collision/create-options', { ...current, handoff }) }
    },
    {
      outdated: (e) =>
        isOf(e, api.id, view.view) ||
        (e.kind === 'doc-changed' && e.project === api.id) ||
        (e.kind === 'viewport-changed' && e.change === 'Camera'),
    },
  )
  const info = $derived(inventory.value?.current === target ? inventory.value?.info : undefined)
  const chosen = $derived(info?.available.filter((layer) => prefs.checked(layer)) ?? [])
  const selection = $derived(JSON.stringify([page.version, info?.selected]))
  const kinds: Kind[] = ['Square', 'Triangle', 'Circle', 'SemiCircle', 'SelectedFlver', 'UserDefined']
  const captions: Record<Kind, string> = {
    Square: 'Square',
    Triangle: 'Triangle',
    Circle: 'Circle',
    SemiCircle: 'SemiCircle',
    SelectedFlver: 'Selected_Flver',
    UserDefined: 'User_Defined',
  }
  const shapes = $derived(
    kinds.map((value) => ({
      value,
      label: c('Create_Shape_' + captions[value]),
      disabled: value === 'SelectedFlver' && !info?.selected.length,
    })),
  )
  const facing = $derived(
    ['Up', 'Down'].map((value) => ({ value, label: t('HAVOK_CollisionGeneratorFacing_' + value) })),
  )
  let kind = $state<Kind>('Square')
  let up = $state(true)
  let width = $state(1)
  let length = $state(1)
  let size = $state(1)
  let circle = $state({ radius: 1, segments: 24 })
  let semi = $state({ radius: 1, segments: 24 })
  let material = $state(1)
  let typed = $state.raw<{ map: number; value: string }>()
  const number = $derived(typed && typed.map === id ? typed.value : (info?.suggestion ?? ''))
  let points = $state<number>()
  let source = $state.raw<CreationShape>()
  const arc = $derived(kind === 'Circle' ? circle : semi)
  const parameters = $derived(cfg.MapEditor_CollisionEditor_Show_Create_Parameters ?? true)
  const materials = $derived(cfg.MapEditor_CollisionEditor_Show_Create_Material ?? true)
  const primitive = $derived(kind !== 'SelectedFlver' && kind !== 'UserDefined')
  const line = $derived(kind === 'UserDefined' && cfg.MapEditor_CollisionEditor_User_Mode === 0)
  const shape = $derived.by<CreationShape | undefined>(() => {
    switch (kind) {
      case 'Square':
        return { kind, width, length }
      case 'Triangle':
        return { kind, size }
      case 'Circle':
      case 'SemiCircle':
        return { kind, radius: arc.radius, segments: arc.segments }
      case 'SelectedFlver':
        return source
      case 'UserDefined':
        return points ? { kind, version: points } : undefined
    }
  })
  const request = $derived.by<PreviewRequest | undefined>(() => {
    if (
      !target ||
      !info ||
      !shape ||
      !number ||
      !chosen.length ||
      !prefs.ready ||
      inventory.value?.version !== page.version
    )
      return
    const fall = chosen.includes('FallProtection') ? prefs.fall(info.armored) : null
    return { target, number, shape, up, material, layers: chosen, fall }
  })
  $effect(() => {
    if (kind === 'SelectedFlver' && info && !info.selected.length) kind = 'Square'
  })
  function choose(value: Kind) {
    points = undefined
    source = undefined
    kind = value
  }
</script>

{#if inventory.error}<ErrorPanel error={inventory.error} onretry={inventory.refresh} />{/if}
{#if !map || !target}
  <p>{c('Create_No_Map')}</p>
{:else if !info || !prefs.ready}
  <p role="status">{t('KIT_Loading')}</p>
{:else if !info.available.includes('High')}
  <p class="warning">{c('Create_No_Binder', map.name)}</p>
{:else}
  {#if created && info.handoff === created.model}
    <Button onclick={() => send({ kind: 'Frame', object: created!.object })} tip={tip('HandOff_Select')}>
      {c('HandOff_Select', created.model)}
    </Button>
  {/if}
  <div class="choice"><span>{c('Create_Map_Header')}</span><strong>{map.name}</strong></div>
  <Section title={c('Create_Types_Header')} tip={tip('Create_Types_Header')}>
    {#each page.layers as layer (layer)}
      {const enabled = $derived(info.available.includes(layer))}
      <Checkbox
        checked={enabled && prefs.checked(layer)}
        disabled={!enabled}
        tip={enabled ? undefined : c('Create_Type_No_Binder', map.name, label(layer))}
        onchange={(on) => prefs.choose(layer, on)}
      >
        {label(layer)}
      </Checkbox>
    {/each}
    {#if !chosen.length}<p class="warning">{c('Create_Types_None')}</p>
    {:else if !chosen.includes('High')}<p class="warning">{c('Create_Types_No_High')}</p>{/if}
  </Section>
  {#if chosen.includes('FallProtection')}<Fall {prefs} armored={info.armored} />{/if}

  <div class="choice">
    <span>{c('Create_Shape_Header')}</span>
    <Select
      label={c('Create_Shape_Header')}
      options={shapes}
      value={kind}
      tip={tip('Create_Shape_Header')}
      onselect={(value) => choose(value as Kind)}
    />
  </div>
  {#if primitive && info.orb}
    <p>
      {c('Create_Orb_Position', cfg.PlacementOrb_Distance ?? 5, info.orb.map((n) => Number(n.toFixed(2))).join(', '))}
    </p>
  {/if}
  {#if kind === 'SelectedFlver'}
    <FlverMeshes {target} {prefs} {selection} onchange={(value) => (source = value)} />
  {:else if kind === 'UserDefined'}
    <PointShape owner="Collision" {up} onchange={(version, valid) => (points = valid ? version : undefined)} />
  {:else}
    <Section
      title={c('Create_Parameters_Header')}
      bind:open={() => parameters, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Create_Parameters: open })}
    >
      {#if parameters}
        {#if kind === 'Square'}
          <Measure
            label={c('Create_Width')}
            value={width}
            range={{ min: 0.01, step: 0.1 }}
            onchange={(v) => (width = v)}
          />
          <Measure
            label={c('Create_Length')}
            value={length}
            range={{ min: 0.01, step: 0.1 }}
            onchange={(v) => (length = v)}
          />
        {:else if kind === 'Triangle'}
          <Measure
            label={c('Create_Size')}
            value={size}
            range={{ min: 0.01, step: 0.1 }}
            onchange={(v) => (size = v)}
          />
        {:else}
          <Measure
            label={c('Create_Radius')}
            value={arc.radius}
            range={{ min: 0.01, step: 0.1 }}
            onchange={(v) => (arc.radius = v)}
          />
          <Measure
            label={c('Create_Segments')}
            value={arc.segments}
            range={{ min: kind === 'Circle' ? 3 : 2, step: 1 }}
            onchange={(v) => (arc.segments = Math.round(v))}
          />
        {/if}
      {/if}
    </Section>
  {/if}
  {#if !line}
    <div class="choice">
      <span>{c('Create_Facing_Header')}</span>
      <Select
        label={c('Create_Facing_Header')}
        options={facing}
        value={up ? 'Up' : 'Down'}
        onselect={(v) => (up = v === 'Up')}
        tip={tip(
          kind === 'UserDefined' && cfg.MapEditor_CollisionEditor_User_Mode === 2
            ? 'User_Facing_Box'
            : 'Create_Facing_Input',
        )}
      />
    </div>
  {/if}
  <Section
    title={c('Create_Material_Header')}
    bind:open={() => materials, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Create_Material: open })}
  >
    {#if materials}<MaterialPicker value={material} onchange={(v) => (material = v)} />{/if}
  </Section>
  <div class="choice">
    <span>{c('Create_Model_Header')}</span>
    <TextField
      label={c('Create_Model_Header')}
      value={number}
      maxlength={info.max}
      placeholder={info.example}
      target={map.id}
      oncommit={(value, map) => (typed = { map, value })}
    />
  </div>
  <CreatePreviewPanel {prefs} {request} {submit} version={page.version} />
{/if}

<style>
  .choice {
    display: grid;
    grid-template-columns: minmax(0, 0.8fr) minmax(0, 1.2fr);
    gap: 0.4rem;
    align-items: center;
  }
  .choice span {
    overflow-wrap: anywhere;
  }
</style>
