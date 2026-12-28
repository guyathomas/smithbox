<script lang="ts">
  import { RangeField, type Range } from '$lib/kit'
  const {
    label,
    value,
    range,
    onchange,
    disabled = false,
  }: {
    label: string
    value: number
    range: Range
    onchange: (value: number) => unknown
    disabled?: boolean
  } = $props()
</script>

<div class="measure">
  <span>{label}</span>
  <RangeField {label} {value} {range} {onchange} {disabled} bare />
</div>

<style>
  .measure {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(5.5rem, 1fr);
    gap: 0.4rem;
    align-items: center;
  }
  span {
    overflow-wrap: anywhere;
  }
</style>
