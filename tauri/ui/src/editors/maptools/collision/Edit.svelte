<script lang="ts">
  import Measure from '$lib/collision/Measure.svelte'
  import Brush from '$lib/collision/Brush.svelte'
  import { Button, Checkbox, Section } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import Cursor from './Cursor.svelte'
  import { c, label, tip, useBindings, type Panel } from './state.svelte'
  const { page, update }: Omit<Panel, 'send'> = $props()
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Link_Layers',
    'MapEditor_CollisionEditor_Link_Distance',
    'MapEditor_CollisionEditor_Show_Controls',
    'MapEditor_CollisionEditor_Brush_Mode',
    'MapEditor_CollisionEditor_Brush_Radius',
  ])
  const config = $derived(prefs.values)
  const keys = useBindings()
  const layer = $derived(page.display.layer)
  const linked = $derived(config.MapEditor_CollisionEditor_Link_Layers ?? true)
  const active = $derived(page.display.mode === 'Edit')
  const controls = $derived(config.MapEditor_CollisionEditor_Show_Controls ?? true)
  const brush = $derived(['Raise', 'Lower', 'Drag', 'Smooth'][config.MapEditor_CollisionEditor_Brush_Mode ?? 0])
</script>

<Button tip={tip(active ? 'Stop' : 'Start')} onclick={() => update({ mode: active ? 'Off' : 'Edit' })}>
  {c(active ? 'Stop' : 'Start')}
</Button>
<Section
  title={c('Controls_Header')}
  tip={tip('Controls_Header')}
  bind:open={() => controls, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Controls: open })}
>
  {#if controls}
    <p>
      {active
        ? c(
            'Mode_Edit',
            label(layer),
            keys.pick,
            c('Brush_Mode_' + brush),
            config.MapEditor_CollisionEditor_Brush_Radius ?? 2,
          )
        : c('Mode_None')}
    </p>
  {/if}
</Section>
<Brush />
<Section title={c('Link_Header')} tip={tip('Link_Header')}>
  {#if layer === 'FallProtection'}
    <p>{c('Link_None', label(layer))}</p>
  {:else}
    <Checkbox
      checked={linked}
      onchange={(next) => prefs.set({ MapEditor_CollisionEditor_Link_Layers: next })}
      tip={tip('Link_Toggle')}
    >
      {c('Link_Toggle')}
    </Checkbox>
    {#if linked}
      <p>{c('Link_Follows', label(layer === 'Low' ? 'High' : 'Low'), label(layer))}</p>
      <Measure
        label={c('Link_Distance_Header')}
        value={config.MapEditor_CollisionEditor_Link_Distance ?? 0.5}
        range={{ min: 0, step: 0.05 }}
        onchange={(distance) => prefs.set({ MapEditor_CollisionEditor_Link_Distance: distance })}
      />
    {/if}
  {/if}
</Section>
<Cursor {page} />
