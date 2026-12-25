<!-- What a number in a behavior stands for, such as an event, and a list to pick another from
     (`HavokPropertyDecorators.BehaviorIndexRow`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Combo, IconButton, t, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { navigate } from '$lib/shell'
  import { run, type IndexOf } from './shared.svelte'

  const { data, place, edit }: PartProps = $props()
  const api = useProject()
  const { role, value, text, tip, tone, options, link } = $derived(data as IndexOf)
</script>

{#snippet show()}
  {#if link}
    {const text = $derived(
      t(link.includes('/event/') ? 'HAVOK_EventView_Show_In_Events' : 'HAVOK_BehaviorView_Show_Variable'),
    )}
    <IconButton plain icon="ExternalLink" label={text} onclick={() => run(navigate(link, api.id))} />
  {/if}
{/snippet}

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
    {@render show()}
  </div>
{/if}

<style>
  div {
    display: flex;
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
