<!-- How something compares with what the game has, and a button to get that back. -->
<script lang="ts">
  import { useProject, type VanillaStatus } from '$lib/api'
  import { Button, t, VanillaMark } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { run } from './shared.svelte'

  const { data, cell, place }: PartProps = $props()

  const api = useProject()
  const mark = $derived(data as { status: VanillaStatus; canRevert: boolean })

  function revert() {
    const { source, objects, view } = place.target
    const [object] = objects
    if (view == null || object === undefined) return
    if (source === 'tae/time-act') run(api.call('tae/time-act/revert', { view, timeAct: object }))
    else if (source === 'tae/animation') run(api.call('tae/animation/revert', { view, animation: object }))
    else run(api.call('tae/event/revert', { view, events: objects }))
  }
</script>

<div class="vanilla">
  <VanillaMark status={mark.status}>{cell.text.join('')}</VanillaMark>
  {#if mark.canRevert}
    <Button tip={t('TAE_PropertiesWindow_Vanilla_Revert_TT')} onclick={revert}>
      {t('TAE_PropertiesWindow_Vanilla_Revert')}
    </Button>
  {/if}
</div>

<style>
  .vanilla {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
</style>
