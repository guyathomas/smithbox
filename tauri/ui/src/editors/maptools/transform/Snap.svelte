<script lang="ts">
  import { Button, Select, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { MapSelection } from '../../../bindings/ed-map/page'
  import type { Report } from '../../../bindings/ed-maptools/transform'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { l } from './shared'
  import NumberSetting from './NumberSetting.svelte'
  import Toggle from './Toggle.svelte'
  let { config, selection }: { config: LiveSettings; selection: MapSelection | undefined } = $props()
  const { api, view, shared } = useMaps()
  const cfg = $derived(config.value)
  const s = (key: string, ...args: unknown[]) => t('MAP_SnapToFloor_' + key, ...args)
  let preview = $state<Report>()
  let message = $state('')
  let result = $state('')
  let busy = $state(false)
  let refresh = $state(0)
  const choices = $derived([l('Down'), l('Up'), '−X', '+X', '−Z', '+Z'])
  const targets = $derived(['Meshes', 'Collision', 'Both'].map((key) => s('Target_' + key)))
  const has = $derived(!!selection?.objects.length)

  $effect(() => {
    const viewId = view.view
    const selected = selection
    void shared.sceneRevision[viewId]
    const options = config.value
    void refresh
    message = ''
    preview = undefined
    if (!options || !selected?.objects.length || busy) return
    let active = true
    let cancel: (() => Promise<void>) | undefined
    const timer = setTimeout(() => {
      const task = api.startTask('map/transform/snap', { view: viewId, preview: true })
      cancel = task.cancel
      task.done.then(
        (value) => {
          if (active) preview = value
        },
        (error) => {
          if (active) message = error.message
        },
      )
    }, 120)
    return () => {
      active = false
      clearTimeout(timer)
      if (cancel) run(cancel())
      run(api.call('map/transform/hide', viewId))
    }
  })

  async function apply() {
    if (busy) return
    busy = true
    result = ''
    try {
      const value = await api.startTask('map/transform/snap', { view: view.view, preview: false }).done
      result = l('Snapped', value.snapped, value.total)
    } finally {
      busy = false
    }
  }
</script>

{#if cfg}
  <span>{s('Direction_Header')}</span>
  <Select
    label={s('Direction_Header')}
    value={String(cfg.MapEditor_SnapToFloor_Direction)}
    options={choices.map((label, i) => ({ label, value: String(i) }))}
    onselect={(v) => run(config.change({ MapEditor_SnapToFloor_Direction: Number(v) }))}
  />
  <span>{s('Target_Header')}</span>
  <Select
    label={s('Target_Header')}
    value={String(cfg.MapEditor_SnapToFloor_Target)}
    options={targets.map((label, i) => ({ label, value: String(i) }))}
    onselect={(v) => run(config.change({ MapEditor_SnapToFloor_Target: Number(v) }))}
  />
  <span>{s('Offset_Header')}</span>
  <NumberSetting {config} label={s('Offset_Header')} field="MapEditor_SnapToFloor_Offset" />
  <span>{s('MaxDistance_Header')}</span>
  <NumberSetting {config} label={s('MaxDistance_Header')} field="MapEditor_SnapToFloor_MaxDistance" min={0.001} />
  <Toggle {config} field="MapEditor_SnapToFloor_Individually" label={s('Individually')} />
  <span role="status">
    {#if !has}{l('Select')}
    {:else if message}{message}
    {:else if !preview}{s('Preview_Waiting')}
    {:else if !preview.snapped}{s('Preview_NoHit')}
    {:else}{s('Preview_Status', preview.snapped, preview.total)}{/if}
    {#if preview?.limited}{l('Limit')}{/if}
  </span>
  <Button disabled={!has || busy} onclick={() => refresh++}>{l('Refresh')}</Button>
  <Button primary disabled={!has || busy} onclick={() => run(apply())}>{s('Apply')}</Button>
  {#if result}<span>{result}</span>{/if}
{/if}
