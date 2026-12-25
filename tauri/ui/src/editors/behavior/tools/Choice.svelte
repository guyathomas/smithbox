<!-- Radio buttons for a few values. -->
<script lang="ts" generics="T extends string">
  import { tooltip } from '$lib/kit'

  interface Props {
    value: T
    options: readonly { value: T; label: string; tip?: string; disabled?: boolean }[]
    label: string
    onselect: (value: T) => void
  }

  let { value, options, label, onselect }: Props = $props()
  const group = $props.id()
</script>

<div class="choices" role="radiogroup" aria-label={label}>
  {#each options as option (option.value)}
    <label {@attach tooltip(option.tip)}>
      <input
        type="radio"
        name={group}
        checked={value === option.value}
        disabled={option.disabled}
        onchange={() => onselect(option.value)}
      />
      {option.label}
    </label>
  {/each}
</div>

<style>
  label {
    display: flex;
    gap: 0.3rem;
    align-items: center;
  }
</style>
