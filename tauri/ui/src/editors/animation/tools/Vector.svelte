<!-- X, Y and Z, each in its field. -->
<script lang="ts">
  import { t, TextField, tooltip } from '$lib/kit'
  import { parse } from '$lib/kit/range'
  import { short } from '../ui/shared.svelte'

  interface Props {
    /** The keys of its texts. */
    label: string
    tip: string
    value: readonly [number, number, number]
    digits: number
    /** What it belongs to, so that a text that is typed doesn't go to something else. */
    target: string
    /** Only the second one, which is all that the root motion turns about. */
    single?: boolean
    onchange: (axis: number, value: number, target: string) => void
  }
  const { label, tip, value, digits, target, single = false, onchange }: Props = $props()
  const axes = $derived(single ? [1] : [0, 1, 2])
</script>

<div class="field" {@attach tooltip({ text: t(tip), wide: true })}>
  <span>{t(label)}</span>
  <div class="axes">
    {#each axes as axis (axis)}
      <TextField
        value={short(value[axis]!, digits)}
        {target}
        inputmode="decimal"
        label={single ? t(label) : `${t(label)} ${'XYZ'[axis]}`}
        oncommit={async (text, of) => onchange(axis, parse(text, {}), of)}
      />
    {/each}
  </div>
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    align-items: baseline;
  }

  .axes {
    display: flex;
    gap: 0.3rem;
  }

  .axes > :global(*) {
    flex: 1;
    min-width: 0;
  }
</style>
