<script lang="ts">
  import { useProject } from '$lib/api'
  import { Combo, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { MaskValues } from '../../../../bindings/ed-map/properties'

  interface Pair {
    section: number
    choices: [number, string][]
    current: number | null
    mixed: boolean
  }

  let { data, row }: PartProps = $props()
  const api = useProject()
  const mask = $derived(data as { values: MaskValues; sections: Pair[] })
</script>

<div class="masks">
  {#each mask.sections as item (item.section)}
    {const pose = $derived(item.section === 2)}
    {const label = $derived(pose ? t('MAP_Props_Pose') : t('MAP_Props_Mask', item.section + 1))}
    <span>{label}</span>
    <Combo
      {label}
      value={item.current === null ? '' : String(item.current)}
      options={[
        { value: '', label: pose ? t('MAP_Props_Clear_Pose') : t('MAP_Props_None') },
        ...item.choices.map(([id, name]) => ({ value: String(id), label: String(id).padStart(2, '0') + ' · ' + name })),
      ]}
      mixed={item.mixed}
      disabled={row.readOnly}
      target={{ values: mask.values, section: item.section }}
      onselect={(value, target) =>
        api.call('map/properties/asset-mask', { ...target, mask: value === '' ? null : Number(value) })}
    />
  {/each}
</div>

<style>
  .masks {
    display: grid;
    grid-template-columns: auto minmax(5rem, 1fr);
    align-items: center;
    gap: 0.25rem 0.4rem;
    min-width: 0;
    width: 100%;
  }
  span {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
</style>
