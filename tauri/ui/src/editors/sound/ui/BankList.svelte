<!-- The sound banks by what they are for. A click reads one and shows its sounds (`SoundContainerList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, EmptyState, ErrorPanel, IconButton, t, tooltip, Tree, VanillaMark, type MenuItem } from '$lib/kit'
  import { defineMenus, settingsOf } from '$lib/shell'
  import Header from './Header.svelte'
  import { bankActs, bankCog, bankMenu, playOnSelect, settingKeys } from './menus'
  import { listOutdated, run, useSound } from './shared.svelte'

  const sound = useSound()
  const { api, view, answer } = sound
  const panel = $derived(sound.panel)
  const acts = $derived(panel && bankActs(sound, panel))
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof Tree>>()

  $effect(() => view.describe(panel?.bank?.name ?? ''))

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('sound/files/status-version').catch(() => seen)
      if (now !== seen) list?.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  defineMenus({ editor: 'sound', view: (): MenuItem[] => [playOnSelect(settings)] })
</script>

{#snippet bank(row: ListRow)}
  {const [name = '', alias, tip, unsaved, problem] = $derived(row.cells)}
  {#if row.heading}
    {name}
  {:else}
    <span class="name" {@attach tooltip({ text: tip ?? '', wide: true })}>
      <VanillaMark status={row.vanilla}>{name}</VanillaMark>
    </span>
    {#if alias}
      <Alias text={alias} mode={settings.values.SoundEditor_Bank_List_Truncate_Aliases ? 'cut' : 'full'} />
    {/if}
    {#if unsaved}
      <span class="unsaved" {@attach tooltip(t('SOUND_Banks_Modified_TT'))}>{unsaved}</span>
    {/if}
    {#if problem}
      <span class="problem" {@attach tooltip(problem)}>{t('SOUND_Banks_Failed')}</span>
    {/if}
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && acts}
  <div class="panel">
    <Header
      title={t('SOUND_Banks_Header')}
      cog={() => bankCog(acts, panel.isWwise, settings)}
      search={panel.searches.banks}
      onsearch={(text, exact) => sound.search('Banks', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Upload"
        label={t('SOUND_Cog_Export_Bank_Wav')}
        tip={t('SOUND_Export_Bank_All_Wav_TT')}
        disabled={acts.wav.disabled}
        onclick={acts.wav.run}
      />
      {#if panel.isWwise}
        <IconButton
          icon="FileAudioO"
          label={t('SOUND_Cog_Export_Bank_Wem')}
          tip={t('SOUND_Cog_Export_Bank_Wem_TT')}
          disabled={acts.wem.disabled}
          onclick={acts.wem.run}
        />
      {/if}
      <IconButton
        icon="Expand"
        label={t('SOUND_Cog_Expand_All')}
        tip={t('SOUND_Cog_Expand_All_TT')}
        disabled={acts.expand.disabled}
        onclick={acts.expand.run}
      />
      <IconButton
        icon="Compress"
        label={t('SOUND_Cog_Collapse_All')}
        tip={t('SOUND_Cog_Collapse_All_TT')}
        disabled={acts.collapse.disabled}
        onclick={acts.collapse.run}
      />
    </Header>
    <Tree
      bind:this={list}
      source="sound/banks"
      args={{ view: view.view }}
      label={t('SOUND_Banks_Header')}
      row={bank}
      multiple={false}
      active={panel.bank?.id}
      outdated={listOutdated(api.id, () => view.view)}
      ontoggle={(row, open) => run(api.call('sound/view/fold', { view: view.view, row: row.id, open }))}
      menu={(row) => bankMenu(sound, row)}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.bankCount ? 'KIT_No_Matches' : 'SOUND_Banks_None')} />
      {/snippet}
    </Tree>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name,
  .unsaved,
  .problem {
    flex: none;
  }

  .unsaved {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .problem {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
