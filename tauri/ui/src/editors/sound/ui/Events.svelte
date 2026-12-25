<!-- The events of a bank: what each does and how many sounds it can play. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, Checkbox, EmptyState, IconButton, t, tooltip, VirtualList } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { SoundPanel } from '../../../bindings/ed-sound/ui'
  import './columns.css'
  import Header from './Header.svelte'
  import { eventActs, eventCog, eventMenu, readEvent, settingKeys } from './menus'
  import { run, soundsOutdated, type SoundView } from './shared.svelte'

  interface Props {
    sound: SoundView
    panel: SoundPanel
  }
  let { sound, panel }: Props = $props()

  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()
  const acts = $derived(eventActs(sound, panel))
  const setPlayOnly = (on: boolean) => sound.api.call('sound/view/play-only', { view: sound.view.view, on })
  const playOnly = $derived({
    label: t('SOUND_Events_Play_Only'),
    tip: t('SOUND_Events_Play_Only_TT'),
    checked: panel.playOnly,
    onselect: () => run(setPlayOnly(!panel.playOnly)),
  })
</script>

{#snippet entry(row: ListRow)}
  {const { index, playing, name, known, alias, actions, count, note } = $derived(readEvent(row))}
  <span class="sound-columns events">
    <span>{playing ? `> ${index}` : index}</span>
    <span
      class={['kit-cut', { muted: known }]}
      {@attach tooltip(known === 'Guess' ? t('SOUND_Event_Name_Guess_TT') : undefined)}
    >
      {known === 'Guess' ? `${name} ?` : name}
    </span>
    <span>
      {#if alias}
        <Alias text={alias} mode={settings.values.SoundEditor_Event_List_Truncate_Aliases ? 'cut' : 'full'} />
      {/if}
    </span>
    <span class="kit-cut muted">{actions}</span>
    <span class={['kit-cut', { muted: note }]} {@attach tooltip(note)}>{count}</span>
  </span>
{/snippet}

<Header
  title={t('SOUND_Tab_Events')}
  cog={() => eventCog(acts, playOnly, settings)}
  search={panel.searches.events}
  onsearch={(text, exact) => sound.search('Events', text, exact)}
  onleave={() => list?.focus()}
>
  <IconButton
    icon="Play"
    label={t('SOUND_Cog_Play_Event')}
    tip={t('SOUND_Cog_Play_Event_TT')}
    disabled={acts.play.disabled}
    onclick={acts.play.run}
  />
  <IconButton
    icon="Upload"
    label={t('SOUND_Cog_Export_Event_Wav')}
    tip={t('SOUND_Export_Event_Wav_TT')}
    disabled={acts.wav.disabled}
    onclick={acts.wav.run}
  />
  <Checkbox checked={panel.playOnly} tip={t('SOUND_Events_Play_Only_TT')} onchange={setPlayOnly}>
    {t('SOUND_Events_Play_Only')}
  </Checkbox>
</Header>
<div class="sound-columns events titles">
  <span>{t('SOUND_Column_Index')}</span>
  <span>{t('SOUND_Column_Event')}</span>
  <span>{t('SOUND_Column_Alias')}</span>
  <span>{t('SOUND_Column_Actions')}</span>
  <span>{t('SOUND_Column_Sounds')}</span>
</div>
<div class="list">
  <VirtualList
    bind:this={list}
    source="sound/events"
    args={{ view: sound.view.view }}
    label={t('SOUND_Tab_Events')}
    row={entry}
    multiple={false}
    active={panel.event ?? undefined}
    outdated={soundsOutdated(sound.api.id, () => sound.view.view)}
    onactivate={(row) => sound.playEvent(row.id)}
    menu={(row) => eventMenu(sound, row)}
  >
    {#snippet empty()}
      <EmptyState title={t(panel.bank?.eventCount ? 'KIT_No_Matches' : 'SOUND_Events_None')} />
    {/snippet}
  </VirtualList>
</div>

<style>
  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
</style>
