<!-- The files with event scripts. The view reads one when it is selected for the first time. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, EmptyState, ErrorPanel, Icon, IconButton, t, tooltip, VanillaMark, VirtualList } from '$lib/kit'
  import { mergeFromFile } from '$lib/merge/from-file'
  import { defineMenus, settingsOf } from '$lib/shell'
  import AliasField from './AliasField.svelte'
  import Header from './Header.svelte'
  import { aliasOf, listCog, saveSettings, settingKeys } from './menus'
  import { listOutdated, run, useEmevd } from './shared.svelte'

  const emevd = useEmevd()
  const { api, view, answer } = emevd
  const panel = $derived(emevd.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()

  $effect(() => view.describe(panel?.file?.name ?? ''))
  // Without it the names of the entities of the map aren't known
  const shown = $derived(panel?.file?.read ? panel.file.file : undefined)
  $effect(() => {
    if (shown !== undefined) run(api.startTask('emevd/view/read-map', { view: view.view }).done)
  })

  const jump = $derived.by(() => {
    const file = panel?.file?.file
    return file === undefined ? undefined : () => run(list!.reveal(file))
  })
  defineMenus({
    editor: 'emevd',
    file: () => [
      mergeFromFile(api, view, 'emevd', 'EmevdEditor', 'EMEVD_Merge_From_File_Action', ['emevd', 'dcx']),
      '-',
      ...saveSettings(settings),
    ],
  })

  let named = $state.raw<ListRow>()
</script>

{#snippet file(row: ListRow)}
  {const [name, alias = '', count, problem, unsaved] = $derived(row.cells)}
  <VanillaMark status={row.vanilla}>{name}{unsaved}</VanillaMark>
  {#if settings.values.EmevdEditor_File_List_Display_Aliases}
    <Alias text={alias} mode={settings.values.EmevdEditor_File_List_Truncate_Aliases ? 'cut' : 'full'} />
  {/if}
  {#if problem}
    <span class="problem" {@attach tooltip(problem)}><Icon name="ExclamationTriangle" /></span>
  {:else if settings.values.EmevdEditor_File_List_Display_Event_Count}
    <span class="count">{count}</span>
  {/if}
{/snippet}

{#snippet alias()}{#if named}<AliasField {api} item={named.id} value={aliasOf(named)} />{/if}{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('EMEVD_FileList_Header')}
      cog={() => listCog('File', settings, jump)}
      search={panel.fileSearch}
      onsearch={(text, exact) => emevd.search('Files', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton icon="Crosshairs" label={t('EMEVD_FileList_Jump_TT')} disabled={!jump} onclick={jump} />
    </Header>
    <VirtualList
      bind:this={list}
      source="emevd/view-files"
      args={{ view: view.view }}
      label={t('EMEVD_FileList_Header')}
      row={file}
      multiple={false}
      active={panel.file?.file}
      outdated={listOutdated(api.id, () => view.view)}
      menu={(row) => {
        if (!row) return []
        named = row
        return [{ label: t('EMEVD_Alias_Menu'), tip: t('EMEVD_Alias_Menu_File_TT'), items: [{ fields: alias }] }]
      }}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.fileSearch.text ? 'EMEVD_List_No_Match' : 'EMEVD_FileList_No_Files')} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .count {
    flex: none;
    color: var(--kit-muted);
  }

  .problem {
    flex: none;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
