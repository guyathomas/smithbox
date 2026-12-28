<script lang="ts">
  import type { Snippet } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Button, ColorField, ErrorPanel, Section, t, type Color } from '$lib/kit'
  import { settingsOf, navigate } from '$lib/shell'
  import { run } from '../../map/ui/shared.svelte'
  import type { Report, Tint, Set as TextureSet, Shift as ColourShift } from '../../../bindings/ed-maptools/variant'
  import Make from './Make.svelte'
  import Shift from './Shift.svelte'

  let {
    asset,
    view,
    editor,
    makeNow = false,
    collision,
    onchange,
  }: {
    asset: string
    editor: 'map' | 'model'
    view: number
    makeNow?: boolean
    collision?: Snippet
    onchange?: () => void
  } = $props()
  const api = useProject()
  const l = (key: string, ...args: unknown[]) => t('MODEL_VariantTool_' + key, ...args)
  const a = (key: string, ...args: unknown[]) => t('MAP_AssetVariant_' + key, ...args)
  const prefs = settingsOf([
    'MapEditor_VariantTool_Show_Make',
    'MapEditor_VariantTool_Show_Tint',
    'MapEditor_VariantTool_Show_Colour_Shift',
    'MapEditor_VariantTool_Show_Collision',
    'ModelEditor_VariantTool_Show_Tint',
    'ModelEditor_VariantTool_Show_Colour_Shift',
    'ModelEditor_VariantTool_Show_Collision',
  ])
  const prefix = $derived(
    editor === 'map' ? ('MapEditor_VariantTool_Show_' as const) : ('ModelEditor_VariantTool_Show_' as const),
  )
  const showTint = $derived(
    prefs.values[(prefix + 'Tint') as 'MapEditor_VariantTool_Show_Tint' | 'ModelEditor_VariantTool_Show_Tint'] ?? true,
  )
  const showShift = $derived(
    editor === 'map'
      ? (prefs.values.MapEditor_VariantTool_Show_Colour_Shift ?? true)
      : (prefs.values.ModelEditor_VariantTool_Show_Colour_Shift ?? true),
  )
  const showCollision = $derived(
    editor === 'map'
      ? (prefs.values.MapEditor_VariantTool_Show_Collision ?? true)
      : (prefs.values.ModelEditor_VariantTool_Show_Collision ?? true),
  )
  const showMake = $derived(editor !== 'map' || (prefs.values.MapEditor_VariantTool_Show_Make ?? true))
  const valid = $derived(/^(aeg\d{3}_\d{3}|o\d{4}(?:\d\d)?)$/i.test(asset))
  const family = resource(async () => (valid ? api.call('map/variant/family', asset) : null))
  const record = $derived(family.value?.record)
  const host = $derived({ editor, view })
  const colors = resource(async () => (record && showTint ? api.call('map/variant/tints', asset) : []), {
    outdated: (e) => (e.kind === 'doc-changed' || e.kind === 'files-changed') && e.project === api.id,
  })
  const sets = resource(async () => (record && showShift ? api.startTask('map/variant/sets', asset).done : []), {
    outdated: (e) => e.kind === 'textures-saved' && e.project === api.id,
  })
  let source = $state('')
  const making = $derived(source === asset)
  $effect(() => {
    if (makeNow) source = asset
    else if (source !== asset) source = ''
  })
  let busy = $state(false)
  let result = $state.raw<Report & { source: string }>()
  let params = $state(false)
  let saved = $state('')
  const open = (model: string) => run(navigate('model/load/' + model.toLowerCase() + '/Asset', api.id))
  function created(report: Report, rows: boolean, source: string) {
    params = rows
    saved = ''
    result = { ...report, source }
    family.refresh()
    onchange?.()
  }
  async function save(which: 'param' | 'material') {
    busy = true
    try {
      const report = await api.startTask('files/save', { editor: which, scope: { kind: 'All' } }).done
      if (report.failed.length) throw new Error(report.failed.map((f) => f.name + ' ' + f.error.message).join('\n'))
      saved = t('MAP_Variant_Saved', report.saved.length)
    } finally {
      busy = false
    }
  }
  function tint(v: Color, target: { variant: string; tint: Tint; host: typeof host }) {
    const values = [v.r, v.g, v.b, v.a].slice(0, target.tint.values.length)
    return api.call('map/variant/tint', { ...target, values })
  }
  function change(set: TextureSet, shift: ColourShift) {
    if (busy) return
    busy = true
    run(
      api.startTask('map/variant/shift', { variant: asset, host, set, shift }).done.finally(() => {
        busy = false
        family.refresh()
        sets.refresh()
      }),
    )
  }
</script>

{#if !valid}
  <p>{l('No_Asset')}</p>
{:else if family.error}
  <ErrorPanel error={family.error} onretry={family.refresh} />
{:else if family.value}
  {#snippet makeButton()}
    <div class="row">
      <code>{asset}</code>
      <Button disabled={busy} onclick={() => (source = asset)}>{a('Context')}</Button>
    </div>
    {#if family.value?.children.length}
      <div class="row">
        {#each family.value.children as child (child)}
          <Button onclick={() => open(child)}>{child}</Button>
        {/each}
      </div>
    {/if}
  {/snippet}
  {#if editor === 'map'}
    <Section
      title={t('MAP_VariantTool_Make_Header')}
      bind:open={() => showMake, (v) => prefs.set({ MapEditor_VariantTool_Show_Make: v })}
    >
      {#if showMake}{@render makeButton()}{/if}
    </Section>
  {:else}
    {@render makeButton()}
  {/if}
  {#if making}
    <Make
      bind:open={() => making, (v) => (source = v ? asset : '')}
      {asset}
      view={editor === 'map' ? view : null}
      {created}
    />
  {/if}
  {#if result}
    <div role="status">
      <p>{a('Done', result.source, result.variant, result.written.length)}</p>
      <div class="row">
        <Button onclick={() => open(result!.variant)}>{a('Open_Model_Editor')}</Button>
        {#if params}<Button disabled={busy} onclick={() => run(save('param'))}>{a('Save_Params')}</Button>{/if}
        {#if result.materials}<Button disabled={busy} onclick={() => run(save('material'))}>
            {a('Save_Materials')}
          </Button>{/if}
        <Button onclick={() => (result = undefined)}>{a('Close')}</Button>
      </div>
      {#if saved}<p>{saved}</p>{/if}
    </div>
  {/if}
  {#if record}
    <p>{l('Of', asset, record.Source)}</p>
    <Section title={l('Tint_Header')} bind:open={() => showTint, (v) => prefs.set({ [prefix + 'Tint']: v })}>
      {#if showTint}
        {#if colors.error}<ErrorPanel error={colors.error} onretry={colors.refresh} />{/if}
        {#each Object.values(record.Materials) as material (material)}
          <b>{material}</b>
          {#each colors.value?.filter((v) => v.material === material) ?? [] as row (row.file + '-' + row.index)}
            <div class="row">
              <ColorField
                value={{ r: row.values[0]!, g: row.values[1]!, b: row.values[2]!, a: row.values[3] ?? 1 }}
                label={row.name}
                alpha={row.values.length > 3}
                target={{ variant: asset, tint: row, host }}
                oncommit={tint}
              />
              <span>{row.name}</span>
            </div>
          {:else}
            {#if !colors.loading}<p>{l('Tint_No_Colours', material)}</p>{/if}
          {/each}
        {:else}
          <p>{l('Tint_None')}</p>
        {/each}
      {/if}
    </Section>
    <Section title={l('Shift_Header')} bind:open={() => showShift, (v) => prefs.set({ [prefix + 'Colour_Shift']: v })}>
      {#if showShift}
        {#if family.value.console}
          <p>{l('Shift_Console')}</p>
        {:else if sets.error}
          <ErrorPanel error={sets.error} onretry={sets.refresh} />
        {:else if sets.value}
          {#each sets.value as set (JSON.stringify(set))}
            <Shift {set} {busy} apply={change} />
          {:else}
            <p>{l(family.value.layout === 'Object' ? 'Shift_None_Object' : 'Shift_None')}</p>
          {/each}
        {/if}
        {#if busy}<p>{l('Shift_Working')}</p>{/if}
      {/if}
    </Section>
    <Section
      title={l('Collision_Header')}
      bind:open={() => showCollision, (v) => prefs.set({ [prefix + 'Collision']: v })}
    >
      {#if showCollision}
        {#if collision}
          {@render collision()}
        {:else if editor === 'map'}
          <p>{t('MAP_VariantTool_Collision')}</p>
          <Button onclick={() => open(asset)}>{a('Open_Model_Editor')}</Button>
        {:else}
          <p>{l('Collision')}</p>
        {/if}
      {/if}
    </Section>
  {:else}
    <p>{editor === 'map' ? t('MAP_VariantTool_Not_Variant', asset) : l('Not_Variant', asset)}</p>
  {/if}
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
    margin: 0.4rem 0;
  }
  p {
    color: var(--kit-muted);
    line-height: 1.4;
  }
  b,
  span,
  code {
    overflow-wrap: anywhere;
  }
</style>
