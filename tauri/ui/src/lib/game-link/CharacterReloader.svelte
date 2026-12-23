<!-- Reloads characters in the running game, so that changes to their files show without a restart. A tool for the Tools
     panel of any editor. Which characters are included belongs to the project, so every editor shows the same. -->
<script lang="ts">
  import { resource, useProject, type ListRow } from '$lib/api'
  import { Alias, Button, Checkbox, ErrorPanel, IconButton, SearchField, t, VirtualList } from '$lib/kit'
  import { useGameLink } from './link'
  import Section from './Section.svelte'

  const api = useProject()
  const link = useGameLink()
  const reloader = resource(() => api.call('game-link/character-reloader'))

  let filter = $state.raw({ filter: '', exact: false })
  let reloading = $state(false)
  let error = $state.raw<unknown>()

  /** Also when the file watcher or another view does it. */
  const running = $derived.by(() => {
    const activity = link.value?.activity
    if (reloading || activity === 'ReloadingCharacters') return t('COMMON_CharacterReloader_Reload_Running')
    return activity ? t('MAP_WorldReloader_Busy') : ''
  })
  const disabled = $derived.by(() => {
    if (!link.value) return true
    if (!link.value.available) return link.value.message
    if (running) return running
    return reloader.value?.included ? false : t('COMMON_CharacterReloader_Error_No_Characters_Enabled')
  })

  const include = (characters: number[] | null, included: boolean) =>
    api.call('game-link/include-characters', { characters, included })

  async function reload() {
    error = undefined
    reloading = true
    try {
      await api.startTask('game-link/reload-characters').done
    } catch (reason) {
      error = reason
    } finally {
      reloading = false
    }
  }
</script>

{#snippet character(row: ListRow)}
  <Checkbox checked={row.cells[2] === 'included'} target={row.id} onchange={(checked, id) => include([id], checked)}>
    {row.cells[0]}
  </Checkbox>
  <Alias mode="cut" text={row.cells[1] ?? ''} />
{/snippet}

<div class="tool">
  <p>{t('COMMON_CharacterReloader_Hint')}</p>
  {#if reloader.value?.supported}
    <Section
      title={t('COMMON_CharacterReloader_Inclusion_List_Header')}
      tip={t('COMMON_CharacterReloader_Inclusion_List_Header_TT')}
    >
      <div class="box">
        <div class="search">
          <SearchField
            value={filter.filter}
            exact={filter.exact}
            onfilter={(text, exact) => void (filter = { filter: text, exact })}
          />
          <IconButton
            icon="Plus"
            label={t('COMMON_CharacterReloader_Inclusion_Toggle_All_TT')}
            onclick={() => include(null, true)}
          />
          <IconButton
            icon="Minus"
            label={t('COMMON_CharacterReloader_Inclusion_Clear_All_TT')}
            onclick={() => include(null, false)}
          />
        </div>
        <div class="list">
          <VirtualList
            source="game-link/characters"
            args={filter}
            label={t('COMMON_CharacterReloader_Inclusion_List_Header')}
            row={character}
            selectable={false}
          />
        </div>
      </div>
    </Section>
    <Section title={t('COMMON_CharacterReloader_Actions_Header')} tip={t('COMMON_CharacterReloader_Actions_Header_TT')}>
      <div class="reload">
        <Button {disabled} tip={t('COMMON_CharacterReloader_Reload_Characters_TT')} onclick={reload}>
          {t('COMMON_CharacterReloader_Reload_Characters')}
        </Button>
        <span role="status">{running}</span>
      </div>
      {#if error}<div class="wide"><ErrorPanel compact {error} /></div>{/if}
      {#if link.error && !link.value}<div class="wide"><ErrorPanel compact error={link.error} /></div>{/if}
    </Section>
    <Section title={t('COMMON_CharacterReloader_Options_Header')} tip={t('COMMON_CharacterReloader_Options_Header_TT')}>
      <Checkbox
        checked={reloader.value.watches}
        tip={t('COMMON_CharacterReloader_Detect_File_Changes_TT')}
        onchange={(checked) => api.call('game-link/watch-characters', checked)}
      >
        {t('COMMON_CharacterReloader_Detect_File_Changes')}
      </Checkbox>
    </Section>
  {:else if reloader.value}
    <p>{t('COMMON_CharacterReloader_Not_Supported')}</p>
  {:else if reloader.error}
    <ErrorPanel error={reloader.error} onretry={reloader.refresh} />
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    padding: 0.6rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .box {
    align-self: stretch;
    border: 1px solid var(--kit-line);
  }

  .search {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
    padding: 0.3rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .list {
    display: flex;
    height: 14rem;
  }

  .reload {
    display: flex;
    align-items: center;
    gap: var(--kit-gap);
  }

  .reload > :global(button) {
    flex: none;
  }

  .wide {
    align-self: stretch;
  }
</style>
