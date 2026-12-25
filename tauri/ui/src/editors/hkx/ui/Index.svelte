<!-- What a number in a behavior stands for, such as an event, and a list to pick another from
     (`HavokPropertyDecorators.BehaviorIndexRow`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Combo, t, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { IndexOf } from './shared.svelte'

  const { data, place, edit }: PartProps = $props()
  const api = useProject()
  const { role, value, text, tip, tone, options } = $derived(data as IndexOf)
</script>

{#if options === null}
  <span class={tone} {@attach tooltip({ text: tip, wide: true })}>{text}</span>
{:else}
  <div class={tone}>
    <Combo
      {value}
      {text}
      {tip}
      label={role}
      target={place}
      options={() => api.call('props/options', { source: place.target.source, name: options })}
      onselect={(chosen, target) => edit([chosen], target)}
      placeholder={t('HAVOK_BehaviorIndex_Search_Hint')}
    />
  </div>
{/if}

<style>
  div {
    width: 100%;
  }

  .none {
    color: var(--kit-muted);
  }

  .missing,
  .missing :global(button) {
    color: var(--kit-error);
  }
</style>
