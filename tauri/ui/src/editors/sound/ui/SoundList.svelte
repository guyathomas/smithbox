<!-- The sounds and the events of the bank that this view shows (`SoundEntryList.cs`, `SoundEventList.cs`). Enter or a double
     click plays one, and Space pauses. -->
<script lang="ts">
  import { EmptyState, ErrorPanel, isTextEntry, t, Tabs } from '$lib/kit'
  import type { SoundTab } from '../../../bindings/ed-sound/ui'
  import Entries from './Entries.svelte'
  import Events from './Events.svelte'
  import { readBank, run, useSound } from './shared.svelte'

  const sound = useSound()
  const { api, view, answer } = sound
  const panel = $derived(sound.panel)
  const bank = $derived(panel?.bank)

  function pause(event: KeyboardEvent) {
    if (event.key !== ' ' || event.ctrlKey || event.altKey || event.metaKey) return
    const target = event.target as Element
    // They have a use for it themselves
    if (isTextEntry(target) || target.closest('button, input, [role="tab"], [role="menu"]')) return
    event.preventDefault()
    event.stopPropagation()
    run(api.call('sound/pause'))
  }
  const show = (tab: string) => run(api.call('sound/view/tab', { view: view.view, tab: tab as SoundTab }))
</script>

{#snippet list(tab: string)}
  {#if panel}
    <div class="panel">
      {#if tab === 'Events'}<Events {sound} {panel} />{:else}<Entries {sound} {panel} />{/if}
    </div>
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if !bank}
  <EmptyState title={t('SOUND_Sounds_Select_Bank')} />
{:else if bank.state === 'Failed'}
  <ErrorPanel title={bank.name} error={bank.error} onretry={() => run(readBank(api, view.view, bank.id))} />
{:else if bank.state !== 'Read'}
  <EmptyState title={t('SOUND_Sounds_Loading', bank.name)} />
{:else if panel}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="panel" onkeydowncapture={pause}>
    {#if bank.hasEvents}
      <Tabs
        label={bank.name}
        selected={panel.tab}
        onselect={show}
        tabs={[
          { id: 'Sounds', label: `${t('SOUND_Tab_Sounds')} (${bank.soundCount})` },
          { id: 'Events', label: `${t('SOUND_Tab_Events')} (${bank.eventCount})` },
        ]}
        children={list}
      />
    {:else}
      {@render list('Sounds')}
    {/if}
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
</style>
