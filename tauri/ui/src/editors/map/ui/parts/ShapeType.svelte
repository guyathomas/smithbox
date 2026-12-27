<!-- What an object that can be of several types is, such as the shape of a region. Another choice makes a new one. -->
<script lang="ts">
  import { Select, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'

  const { data, cell, place, edit }: PartProps = $props()
  const types = $derived(data as string[])
</script>

<div class="line">
  <Select
    label={t('MAP_Properties_Shape_Type')}
    value={cell.mixed ? '' : (cell.text[0] ?? '')}
    mixed={cell.mixed}
    target={place}
    options={types.map((type) => ({ value: type, label: type }))}
    onselect={(type, target) => edit([type], target)}
  />
</div>

<style>
  .line {
    display: flex;
    width: 100%;
  }
</style>
