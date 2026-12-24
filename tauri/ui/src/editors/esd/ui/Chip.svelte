<!-- A part of an expression, with the parts in it. What a click does is up to the blocks: this only marks where it is. -->
<script lang="ts">
  import { tooltip } from '$lib/kit'
  import type { EsdChip } from '../../../bindings/ed-esd/ui'
  import Chip from './Chip.svelte'
  import { CHIPS, isLight } from './format'

  interface Props {
    chip: EsdChip
    /** The argument of a command that it is in, or null in a test. */
    arg: number | null
  }

  let { chip, arg }: Props = $props()

  const isValue = $derived(chip.look === 'Literal' || chip.look === 'Enum')
  const isInfix = $derived(chip.look === 'Operator' && chip.inside.length === 2)
</script>

<span
  class={['chip', { light: isLight(chip.look), value: isValue, round: !isInfix }]}
  style:background={CHIPS[chip.look]}
  data-path={JSON.stringify(chip.path)}
  data-arg={arg}
  data-value={isValue || undefined}
  {@attach tooltip(chip.tip ?? undefined)}
>
  {#if isInfix}
    <Chip chip={chip.inside[0]!} {arg} />
    <span>{chip.text}</span>
    <Chip chip={chip.inside[1]!} {arg} />
  {:else}
    <span>{chip.text}</span>
    {#each chip.inside as inside, at (at)}<Chip chip={inside} {arg} />{/each}
  {/if}
  {#if chip.name !== null}<span class="name">{chip.name}</span>{/if}
</span>

<style>
  .chip {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 0.3rem;
    padding: 0 0.35rem;
    border-radius: 4px;
    color: white;
    line-height: 1.25rem;
  }

  .round {
    border-radius: 1rem;
  }

  .light {
    color: #1a1a1a;
  }

  .value {
    cursor: pointer;
  }

  .value:hover {
    filter: brightness(1.12);
  }

  .name {
    opacity: 0.7;
  }
</style>
