<!-- The box over a value of a block that was clicked. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Popup, t, type Anchor } from '$lib/kit'
  import type { EsdBlockAt } from '../../../bindings/ed-esd/ui'
  import { statesOutdated, type Esd } from './shared.svelte'
  import ValueField from './ValueField.svelte'

  interface Props {
    esd: Esd
    block: EsdBlockAt
    arg: number | null
    path: number[]
    /** The transition is in several places, which all change. */
    isShared: boolean
    anchor: Anchor
    onclose: () => void
  }

  let { esd, block, arg, path, isShared, anchor, onclose }: Props = $props()

  let open = $state(true)
  const { api, view } = untrack(() => esd)
  const answer = resource(() => api.call('esd/value', { of: { view: view.view, block, arg }, path }), {
    outdated: statesOutdated(api.id, () => view.view),
  })
  const value = $derived(answer.value)
  // It can be gone, by Undo
  $effect(() => {
    if (answer.error || value === null) onclose()
  })
</script>

{#if value}
  <Popup bind:open {anchor} {onclose} role="dialog" aria-label={value.label}>
    <div class="box">
      <div>
        {value.label}
        {#if value.what}<span class="muted">{value.what}</span>{/if}
      </div>
      {#if value.comment}<div class="muted">{value.comment}</div>{/if}
      {#if isShared}<div class="warning">{t('ESD_Edit_Shared_Warning')}</div>{/if}
      <ValueField {esd} {block} {arg} {value} />
    </div>
  </Popup>
{/if}

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 22rem;
    padding: 0.5rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
