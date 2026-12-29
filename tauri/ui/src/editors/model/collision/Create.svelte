<script lang="ts">
  import { untrack } from 'svelte'
  import { Button, Checkbox, Section, Select, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import MaterialPicker from '$lib/collision/MaterialPicker.svelte'
  import Measure from '$lib/collision/Measure.svelte'
  import type { Kind, Layer, LayerTarget, MeshOptions, Page, ShapeHint } from '../../../bindings/ed-model/collision'
  import { l, label, m, mt, tip, type Panel } from './state.svelte'
  const { page, busy, send }: Panel = $props()
  const prefs = settingsOf([
    'ModelEditor_CollisionTool_Create_High',
    'ModelEditor_CollisionTool_Create_Low',
    'ModelEditor_CollisionTool_Create_Shape_High',
    'ModelEditor_CollisionTool_Create_Shape_Low',
    'ModelEditor_CollisionTool_Create_Allow_Dynamic_Mesh',
    'ModelEditor_CollisionTool_Create_Preview',
    'MapEditor_CollisionEditor_Show_Flver_Meshes',
    'MapEditor_CollisionEditor_Show_Create_Material',
    'MapEditor_CollisionEditor_Show_Flver_Simplify',
    'MapEditor_CollisionEditor_Flver_Simplify',
    'MapEditor_CollisionEditor_Flver_Simplify_Target',
    'MapEditor_CollisionEditor_Flver_Simplify_Max_Error',
    'MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders',
  ])
  const config = $derived(prefs.values)
  const kinds: Kind[] = ['CompressedMesh', 'Box', 'ConvexHull']
  const meshes = $derived(page.meshes ?? [])
  const showMeshes = $derived(config.MapEditor_CollisionEditor_Show_Flver_Meshes ?? true)
  const showMaterial = $derived(config.MapEditor_CollisionEditor_Show_Create_Material ?? true)
  const showSimplify = $derived(config.MapEditor_CollisionEditor_Show_Flver_Simplify ?? true)
  const allowDynamic = $derived(config.ModelEditor_CollisionTool_Create_Allow_Dynamic_Mesh ?? false)
  const layered = $derived(page.layers.length > 1)
  const simplify = $derived(
    config.MapEditor_CollisionEditor_Flver_Simplify
      ? {
          target: config.MapEditor_CollisionEditor_Flver_Simplify_Target ?? 25,
          error: config.MapEditor_CollisionEditor_Flver_Simplify_Max_Error ?? 0.25,
          locked: config.MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders ?? true,
        }
      : null,
  )
  let bodies = $state<Partial<Record<Layer, number>>>({})
  let excluded = $state<number[]>([])
  let material = $state(1)
  let requested = $state<number>()
  let requestedPreview = $state('')
  const options: MeshOptions = $derived({
    meshes: meshes.map((_, i) => i).filter((i) => !excluded.includes(i)),
    material,
    simplify,
  })
  const kindName = (kind: Kind) => l('Create_Shape_' + kind)
  const rowFor = (row: Page['layers'][number]) => {
    const layer = row.layer
    const high = layer === 'High'
    const active =
      !layered ||
      (high
        ? (config.ModelEditor_CollisionTool_Create_High ?? true)
        : (config.ModelEditor_CollisionTool_Create_Low ?? true))
    const chosen = high
      ? config.ModelEditor_CollisionTool_Create_Shape_High
      : config.ModelEditor_CollisionTool_Create_Shape_Low
    const body = Math.min(
      bodies[layer] ??
        Math.max(
          0,
          row.choices.findIndex((b) => b.kinds.length),
        ),
      row.choices.length - 1,
    )
    const choice = row.choices[body]
    const dynamic = !!choice?.dynamic && choice.kinds.length > 1
    const allowed = choice?.kinds.filter((k) => allowDynamic || !dynamic || k !== 'CompressedMesh') ?? []
    const requested = kinds[chosen ?? -1]
    const shape =
      requested && allowed.includes(requested)
        ? requested
        : choice && allowed.includes(choice.current)
          ? choice.current
          : allowed[0]
    const description = !row.exists
      ? l(shape ? 'Create_Makes' : 'Create_No_Template', row.name, page.layers.find((v) => v.layer !== layer)?.name)
      : !shape
        ? l('Create_Unsupported', row.name)
        : l(
            'Create_Replaces' + (row.choices.length > 1 ? '_Body' : '') + (choice?.template ? '_Templated' : ''),
            row.name,
          )
    return { row, layer, active, body, choice, dynamic, allowed, shape, description }
  }
  const rows = $derived(page.layers.map(rowFor))
  const active = $derived(rows.filter((v) => v.active))
  const targets: LayerTarget[] = $derived(
    active.flatMap(({ layer, body, shape }) => (shape ? [{ layer, body, shape }] : [])),
  )
  const previewKinds = $derived([...new Set(targets.map((v) => v.shape).filter((k) => k !== 'CompressedMesh'))])
  const previewKey = $derived(JSON.stringify([page.id, options, previewKinds]))
  const pending = $derived(active.some(({ row }) => row.moved || row.painted))
  const ready = $derived(!!options.meshes.length && !!targets.length && targets.length === active.length)
  const setLayer = (layer: Layer, on: boolean) =>
    layer === 'High'
      ? prefs.set({ ModelEditor_CollisionTool_Create_High: on })
      : prefs.set({ ModelEditor_CollisionTool_Create_Low: on })
  const setShape = (layer: Layer, kind: Kind) =>
    layer === 'High'
      ? prefs.set({ ModelEditor_CollisionTool_Create_Shape_High: kinds.indexOf(kind) })
      : prefs.set({ ModelEditor_CollisionTool_Create_Shape_Low: kinds.indexOf(kind) })
  function hint(value: ShapeHint, index: number) {
    switch (value.kind) {
      case 'Flat':
        return l('Create_Preview_Flat', kindName(previewKinds[index] ?? 'Box'))
      case 'TooMany':
        return l('Create_Preview_Too_Many', value.vertices)
      case 'Box':
        return l(
          value.exact ? 'Create_Preview_Box_Exact' : 'Create_Preview_Box',
          ...value.dimensions.map((d) => Number(d.toFixed(3))),
        )
      case 'Hull':
        return l('Create_Preview_Hull', value.vertices, value.faces)
    }
  }
  $effect(() => {
    if (!page.display.create || busy || (!layered && !page.layers[0]?.exists)) return
    if (!page.meshes) {
      if (requested === page.version) return
      requested = page.version
      untrack(() => void send({ kind: 'Source' }))
      return
    }
    if (requestedPreview === previewKey) return
    const next = previewKey
    const plan = options
    const kinds = previewKinds
    const timer = setTimeout(() => {
      requestedPreview = next
      void send({ kind: 'Preview', options: plan, kinds })
    }, 220)
    return () => clearTimeout(timer)
  })
</script>

<p>{l('Create_Description')}</p>
{#if !layered && !page.layers[0]?.exists}
  <p class="warning">{l('Create_No_File')}</p>
{:else if !meshes.length}
  <p>{busy ? t('KIT_Loading') : l('Create_No_Flver')}</p>
{:else}
  <Section title={l('Create_Source_Header')} tip={tip('Create_Source_Header')}>
    <div class="row">
      <Button tip={mt('Create_Flver_All')} onclick={() => (excluded = [])}>{m('Create_Flver_All')}</Button>
      <Button tip={mt('Create_Flver_None')} onclick={() => (excluded = meshes.map((_, i) => i))}>
        {m('Create_Flver_None')}
      </Button>
    </div>
  </Section>
  <Section
    title={m('Create_Flver_Meshes_Header')}
    tip={mt('Create_Flver_Meshes_Header')}
    bind:open={() => showMeshes, (on) => prefs.set({ MapEditor_CollisionEditor_Show_Flver_Meshes: on })}
  >
    {#if showMeshes}
      <div class="items">
        {#each meshes as mesh, i}
          <Checkbox
            checked={!excluded.includes(i)}
            onchange={(on) => (excluded = on ? excluded.filter((v) => v !== i) : [...excluded, i])}
            tip={m('Create_Preview_Triangles', mesh.triangles)}
          >
            {m('Create_Flver_Mesh', i, mesh.material)}{mesh.parsed === null ? '' : ' (' + mesh.parsed + ')'}
          </Checkbox>
        {/each}
      </div>
    {/if}
  </Section>
  <Section
    title={m('Create_Material_Header')}
    tip={mt('Create_Material_Header')}
    bind:open={() => showMaterial, (on) => prefs.set({ MapEditor_CollisionEditor_Show_Create_Material: on })}
  >
    {#if showMaterial}<MaterialPicker value={material} onchange={(value) => (material = value)} />{/if}
  </Section>
  <Section
    title={m('Create_Flver_Simplify_Header')}
    tip={mt('Create_Flver_Simplify_Header')}
    bind:open={() => showSimplify, (on) => prefs.set({ MapEditor_CollisionEditor_Show_Flver_Simplify: on })}
  >
    {#if showSimplify}
      <Checkbox
        checked={!!simplify}
        tip={mt('Create_Flver_Simplify')}
        onchange={(v) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify: v })}
      >
        {m('Create_Flver_Simplify')}
      </Checkbox>
      {#if simplify}
        <Measure
          label={m('Create_Flver_Simplify_Target')}
          value={simplify.target}
          range={{ min: 1, max: 100, step: 1 }}
          onchange={(target) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Target: target })}
        />
        <Measure
          label={m('Create_Flver_Simplify_Max_Error')}
          value={simplify.error}
          range={{ min: 0.001, step: 0.01 }}
          onchange={(error) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Max_Error: error })}
        />
        <Checkbox
          checked={simplify.locked}
          tip={mt('Create_Flver_Simplify_Lock_Borders')}
          onchange={(locked) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders: locked })}
        >
          {m('Create_Flver_Simplify_Lock_Borders')}
        </Checkbox>
      {/if}
    {/if}
  </Section>
  <Section title={l('Create_Layers_Header')} tip={tip('Create_Layers_Header')}>
    {#each rows as entry (entry.layer)}
      {const { row, layer, body, active, description, allowed, shape, dynamic, choice } = $derived(entry)}
      {#if layered}<Checkbox tip={tip('Create_Layer')} checked={active} onchange={(on) => setLayer(layer, on)}>
          {label(layer)}
        </Checkbox>{/if}
      <p>{description}</p>
      {#if row.choices.length > 1}
        <Select
          label={l('Create_Body', body, choice?.name ?? '-', choice?.shape ?? '-', choice?.motion ?? '-')}
          value={String(body)}
          tip={tip('Create_Body')}
          options={row.choices.map((v, i) => ({
            value: String(i),
            label: l('Create_Body', i, v.name ?? '-', v.shape ?? '-', v.motion ?? '-'),
            disabled: !v.kinds.length,
          }))}
          onselect={(value) => (bodies[layer] = Number(value))}
        />
      {/if}
      {#if shape && allowed.length > 1}
        <Select
          label={l('Create_Shape', kindName(shape))}
          value={shape}
          options={allowed.map((value) => ({ value, label: kindName(value) }))}
          tip={tip('Create_Shape')}
          onselect={(name) => setShape(layer, name as Kind)}
        />
      {/if}
      {#if shape && shape !== 'CompressedMesh'}<p>{l('Create_Shape_' + shape + '_Note')}</p>{/if}
      {#if active && dynamic && shape === 'CompressedMesh'}<p class="warning">
          {l('Create_Shape_Mesh_Dynamic_Warning')}
        </p>{/if}
    {/each}
    {#if rows.some((v) => v.dynamic)}
      <Checkbox
        checked={allowDynamic}
        tip={tip('Create_Allow_Dynamic_Mesh')}
        onchange={(on) => prefs.set({ ModelEditor_CollisionTool_Create_Allow_Dynamic_Mesh: on })}
      >
        {l('Create_Allow_Dynamic_Mesh')}
      </Checkbox>
    {/if}
    {#if previewKinds.length}
      <Checkbox
        checked={config.ModelEditor_CollisionTool_Create_Preview ?? true}
        tip={tip('Create_Preview')}
        onchange={(on) => prefs.set({ ModelEditor_CollisionTool_Create_Preview: on })}
      >
        {l('Create_Preview')}
      </Checkbox>
    {/if}
    {#if page.preview && previewKey === requestedPreview}
      <p>
        {m('Create_Preview_Triangles', page.preview.triangles)}{#if page.preview.before !== page.preview.triangles}
          ({page.preview.before} → {page.preview.triangles}){/if}
      </p>
      {#each page.preview.shapes as item, i}
        <p class={{ warning: item.kind === 'Flat' || item.kind === 'TooMany' }}>{hint(item, i)}</p>
      {/each}
    {/if}
  </Section>
  <Section title={m('Actions_Header')} tip={mt('Actions_Header')}>
    {#if pending}<p class="warning">{l('Create_Drops_Edits')}</p>{/if}
    {#if !ready}<p>{l('Create_Nothing')}</p>{/if}
    <Button
      primary
      disabled={!ready || busy}
      tip={tip('Create_Build')}
      onclick={() => send({ kind: 'Create', targets, options, allowDynamic })}
    >
      {l('Create_Build')}
    </Button>
  </Section>
{/if}
