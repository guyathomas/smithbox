<!-- The sounds of a bank: what each is, how long, and whether it was replaced. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, EmptyState, IconButton, t, tooltip, VanillaMark, VirtualList } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { SoundPanel } from '../../../bindings/ed-sound/ui'
  import './columns.css'
  import Header from './Header.svelte'
  import { listedAct, readSound, settingKeys, soundActs, soundCog, soundMenu } from './menus'
  import { soundsOutdated, type SoundView } from './shared.svelte'

  interface Props {
    sound: SoundView
    panel: SoundPanel
  }
  let { sound, panel }: Props = $props()

  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()
  let count = $state<number>()
  const acts = $derived(soundActs(sound, panel))
  const listed = $derived(listedAct(sound, panel, count ?? 0))
</script>

{#snippet entry(row: ListRow)}
  {const { index, playing, name, silent, alias, length, format, source, replaced, sourceFile } = $derived(
    readSound(row),
  )}
  <span class="sound-columns entries">
    <span>{playing ? `> ${index}` : index}</span>
    <span>
      {#if replaced}<span class="replaced" {@attach tooltip(replaced)}>*</span>{/if}
      <span class={['kit-cut', { muted: silent }]} {@attach tooltip(sourceFile)}>
        {#if silent}{name} {silent}{:else}<VanillaMark status={row.vanilla}>{name}</VanillaMark>{/if}
      </span>
    </span>
    <span>
      {#if alias}
        <Alias text={alias} mode={settings.values.SoundEditor_Entry_List_Truncate_Aliases ? 'cut' : 'full'} />
      {/if}
    </span>
    <span>{length}</span>
    <span class="kit-cut">{format}</span>
    <span class="kit-cut muted">{source}</span>
  </span>
{/snippet}

<Header
  title={t('SOUND_Sounds_Header')}
  cog={() => soundCog(panel, acts, listed, count ?? 0, settings)}
  search={panel.searches.sounds}
  onsearch={(text, exact) => sound.search('Sounds', text, exact)}
  onleave={() => list?.focus()}
>
  <IconButton
    icon="Play"
    label={t('SOUND_Cog_Play_Sound')}
    tip={t('SOUND_Cog_Play_Sound_TT')}
    disabled={acts.play.disabled}
    onclick={acts.play.run}
  />
  <IconButton
    icon="Upload"
    label={t('SOUND_Cog_Export_Sound_Wav')}
    tip={t('SOUND_Export_Wav_TT')}
    disabled={acts.wav.disabled}
    onclick={acts.wav.run}
  />
  <IconButton
    icon="AngleDoubleUp"
    label={t('SOUND_Export_Visible_Wav', count ?? 0)}
    tip={t('SOUND_Export_Visible_Wav_TT')}
    disabled={listed.disabled}
    onclick={listed.run}
  />
</Header>
<div class="sound-columns entries titles">
  <span>{t('SOUND_Column_Index')}</span>
  <span>{t('SOUND_Column_Name')}</span>
  <span>{t('SOUND_Column_Alias')}</span>
  <span>{t('SOUND_Column_Length')}</span>
  <span>{t('SOUND_Column_Format')}</span>
  <span>{t('SOUND_Column_Source')}</span>
</div>
<div class="list">
  <VirtualList
    bind:this={list}
    bind:count
    source="sound/sounds"
    args={{ view: sound.view.view }}
    label={t('SOUND_Sounds_Header')}
    row={entry}
    multiple={false}
    active={panel.sound ?? undefined}
    outdated={soundsOutdated(sound.api.id, () => sound.view.view)}
    onactivate={(row) => sound.play(row.id)}
    menu={(row) => soundMenu(sound, panel, row, count ?? 0, listed)}
  >
    {#snippet empty()}
      <EmptyState title={t(panel.bank?.soundCount ? 'KIT_No_Matches' : 'SOUND_Sounds_None')} />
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

  .replaced {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
