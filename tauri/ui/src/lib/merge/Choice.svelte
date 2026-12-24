<!-- One of a few, all of them in sight. -->
<script lang="ts" generics="T extends string | number">
  import { tooltip } from '$lib/kit'

  interface Props {
    /** The name for screen readers. */
    label: string
    /** Undefined while nothing is chosen. */
    value: T | undefined
    options: readonly { value: T; label: string; tip?: string }[]
    onselect: (value: T) => void
  }

  let { label, value, options, onselect }: Props = $props()
  const name = $props.id()
</script>

<div class="choice" role="radiogroup" aria-label={label}>
  {#each options as option (option.value)}
    <label {@attach tooltip(option.tip)}>
      <input
        type="radio"
        {name}
        checked={option.value === value}
        onchange={(event) => {
          onselect(option.value)
          // It shows what was chosen when that comes back
          event.currentTarget.checked = option.value === value
        }}
      />
      {option.label}
    </label>
  {/each}
</div>

<style>
  .choice {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 0.7rem;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  input {
    margin: 0;
    accent-color: var(--kit-accent);
  }
</style>
