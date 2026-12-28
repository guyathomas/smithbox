<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, RangeField, Section } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { Action } from '../../../bindings/ed-map/scene'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { l } from './shared'

  let { config }: { config: LiveSettings } = $props()
  const { api, view, shared } = useMaps()
  const volume = resource(() => {
    void shared.sceneRevision[view.view]
    return api.call('map/viewport/volume', view.view)
  })
  const plane = $derived(volume.value?.plane)
  const extent = $derived(volume.value?.range)
  function update(action: Action) {
    const index = view.view
    async function change() {
      if (
        typeof action === 'object' &&
        'Enabled' in action &&
        action.Enabled &&
        !config.value?.MapEditor_BasicFilter_NavVolume
      ) {
        await config.change({ MapEditor_BasicFilter_NavVolume: true })
      }
      await api.call('map/viewport/slice', { view: index, action })
      volume.refresh()
    }
    run(change())
  }
</script>

{#if volume.error}
  <ErrorPanel error={volume.error} onretry={volume.refresh} compact />
{:else if plane}
  <Section title={l('Volume')}>
    <Checkbox checked={plane.enabled} onchange={(Enabled) => update({ Enabled })}>{l('Slice')}</Checkbox>
    {#if extent}<span>{l('Extent', extent[0].toFixed(1), extent[1].toFixed(1))}</span>{/if}
    <RangeField
      label={l('Height')}
      value={plane.height}
      range={{ min: extent?.[0], max: extent?.[1], step: 0.1, perUnit: 10 }}
      live
      onchange={(Height) => update({ Height })}
    />
    <Button onclick={() => update('Camera')}>{l('Camera')}</Button>
    <Checkbox checked={plane.cross} onchange={(Cross) => update({ Cross })}>{l('Cross')}</Checkbox>
  </Section>
{/if}
