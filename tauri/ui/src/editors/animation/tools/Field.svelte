<!-- A number of a tool, with its name before it. -->
<script lang="ts">
  import type { ComponentProps } from 'svelte'
  import { RangeField, t, tooltip } from '$lib/kit'

  interface Props {
    /** The keys of its texts. */
    label: string
    tip: string
    value: number
    range: ComponentProps<typeof RangeField>['range']
    disabled?: boolean
  }
  let { label, tip, value = $bindable(), range, disabled = false }: Props = $props()
</script>

<div class="field" {@attach tooltip({ text: t(tip), wide: true })}>
  <span>{t(label)}</span>
  <RangeField {value} {range} label={t(label)} {disabled} onchange={(next) => void (value = next)} bare />
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    align-items: baseline;
  }
</style>
