<!-- The map whose light an editor without maps borrows. -->
<script lang="ts">
  import { Combo } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { BorrowedLight } from '../../../../bindings/ed-map/rendering'
  import Row from '../Row.svelte'
  import { text } from './about'

  const { settings, borrowed }: { settings: LiveSettings; borrowed: BorrowedLight } = $props()

  const options = $derived([
    { value: '', label: text('Environment_Map_Default', borrowed.defaultMap ?? '-') },
    ...borrowed.maps.map((map) => ({ value: map, label: map })),
  ])
  // The volumes of another map have other IDs
  const choose = (map: string) =>
    settings.change({ Viewport_Environment_Map: map, ...(map && { Viewport_Environment_Volume: -1 }) })
</script>

<Row label={text('Environment_Map')} tip={text('Environment_Map_TT', borrowed.map ?? '-')}>
  <Combo
    value={settings.value?.Viewport_Environment_Map ?? ''}
    {options}
    label={text('Environment_Map')}
    onselect={choose}
  />
</Row>
