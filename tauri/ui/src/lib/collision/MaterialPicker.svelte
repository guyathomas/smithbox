<script lang="ts">
  import { Combo, NumberField, Select, tooltip } from '$lib/kit'
  import { collisionSurfaces, materialLabel as l, propertyName } from './materials.svelte'

  let {
    value,
    materials,
    onchange,
    disabled = false,
  }: {
    value: number
    materials?: readonly number[]
    onchange: (next: number) => unknown
    disabled?: boolean
  } = $props()
  const choices = collisionSurfaces()
  const surface = $derived(value % 100)
  const property = $derived(value - surface)

  function raw(text: string) {
    if (!/^[+-]?\d+$/.test(text.trim())) throw new Error(l('Input_TT'))
    return onchange(Math.min(2147483647, Math.max(0, Number(text))))
  }
</script>

<div class="material">
  <div>{l('Applying', choices.describe(value))}</div>
  {#if choices.loaded}
    <Combo
      label={l('Surface')}
      tip={l('Surface_TT')}
      value={String(surface)}
      options={choices.surfaces}
      text={choices.describe(surface)}
      {disabled}
      target={property}
      onselect={(id, prop) => onchange(Number(id) + prop)}
    />
  {:else}
    <div>{l('No_Param')}</div>
  {/if}
  <Select
    label={l('Property')}
    tip={l('Property_TT')}
    value={String(property)}
    options={choices.properties}
    text={propertyName(property)}
    {disabled}
    target={surface}
    onselect={(id, base) => onchange(Number(id) + base)}
  />
  <div {@attach tooltip(l('Input_TT'))}>
    <NumberField label={l('Raw_ID')} value={String(value)} {disabled} oncommit={raw} />
  </div>
  {#if materials}
    <div class="hint">
      {materials.length ? l('Current', materials.map((m) => choices.describe(m)).join(', ')) : l('Current_None')}
    </div>
  {/if}
</div>

<style>
  .material {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.35rem;
    overflow-wrap: anywhere;
  }
  .hint {
    color: var(--kit-muted);
  }
</style>
