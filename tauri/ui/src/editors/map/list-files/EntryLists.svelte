<!-- What the game loads before the player enters a map (`EntryFileListTool.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, SearchField, Section, t, TextField, tooltip, type MenuItem } from '$lib/kit'
  import { item } from '../ui/menus'
  import { copyText, run, useMaps } from '../ui/shared.svelte'
  import FileActions from './FileActions.svelte'
  import FileList from './FileList.svelte'
  import { choicesOf, ofFiles, openFiles } from './files.svelte'
  import FileTable from './FileTable.svelte'

  const { api, view, shared } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))
  const { search, exact } = $derived(choices.entries)

  const answer = ofFiles(
    api,
    () => view.view,
    async () => {
      const state = await api.call('map/entry-lists/state', { view: view.view })
      if (!state || state.count !== null || state.error) return state
      await openFiles(api, 'EntryLists', state.path)
      return api.call('map/entry-lists/state', { view: view.view })
    },
  )
  const list = $derived(answer.value)

  const columns = $derived([
    { id: 'index', label: t('MAPLST_Column_Index'), share: 0.16 },
    { id: 'path', label: t('MAPLST_Column_Path'), share: 0.5 },
    { id: 'hash', label: t('MAPLST_Column_Hash'), share: 0.34 },
  ])

  let entry = $state('')
  let name = $state('')
  /** What was done last, for the list that it was done with. */
  let told = $state.raw({ path: '', text: '' })

  async function add(path: string, blank: boolean) {
    told = { path: '', text: '' }
    const text = await api.startTask('map/entry-lists/add', { view: view.view, path, entry, blank }).done
    told = { path, text }
    entry = ''
  }
  async function copy(path: string) {
    await api.call('map/entry-lists/copy', { view: view.view, path, name })
    name = ''
  }

  const menu =
    (path: string) =>
    ({ id, cells }: ListRow): MenuItem[] => [
      item('MAPLST_Copy_Path', () => copyText(cells[1] ?? '')),
      item('MAPLST_Delete', () => run(api.call('map/entry-lists/delete', { view: view.view, path, entry: id })), {
        danger: true,
      }),
    ]
</script>

<p>{t('MAPLST_Entry_Lists_About')}</p>
<p>{t('MAPLST_Entry_Lists_Names')}</p>
{#if answer.error && !list}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if list === null}
  <p>{t('MAPLST_No_Files')}</p>
{:else if list}
  {const path = $derived(list.path)}
  <Section title={t('MAPLST_Lists')}>
    <FileList
      source="map/entry-lists"
      kind="EntryLists"
      label={t('MAPLST_Lists')}
      placeholder={t('MAPLST_Search_Name_Or_Map')}
      about={([, map = '', mark = '']) => ({ more: map, mark })}
    />
    <FileActions kind="EntryLists" {path} unsaved={list.unsaved} />
  </Section>
  <Section title={t('MAPLST_New_List')} tip={t('MAPLST_Copy_List_About')}>
    <div class="line">
      <TextField
        value={name}
        label={t('MAPLST_New_List')}
        placeholder="e3002960"
        oncommit={(text) => void (name = text)}
      />
      <Button tip={t('MAPLST_Copy_List_TT')} onclick={() => run(copy(path))}>
        {t('MAPLST_Copy_List')}
      </Button>
    </div>
  </Section>
  {#if list.error}
    <p role="alert">{t('MAPLST_Unreadable', list.error)}</p>
  {:else}
    <Section title={t('MAPLST_Owner', list.name)}>
      {#if list.map}<p>{t('MAPLST_Of_Map', list.map, list.alias)}</p>{/if}
      {#each list.owner as line (line)}<p>{line}</p>{/each}
      {#if list.object !== null}
        {const object = $derived(list.object)}
        <div>
          <Button tip={t('MAPLST_Select_Owner_TT')} onclick={() => run(shared.select(api, view.view, object))}>
            {t('MAPLST_Select_Owner')}
          </Button>
        </div>
      {/if}
    </Section>
    <Section title={t('MAPLST_Entries_Count', list.count ?? 0)} fill>
      <div class="search">
        <SearchField value={search} {exact} onfilter={(search, exact) => void (choices.entries = { search, exact })} />
      </div>
      <FileTable
        source="map/entry-lists/entries"
        args={{ path, search, exact }}
        label={t('MAPLST_Entries')}
        {columns}
        menu={menu(path)}
      >
        {#snippet cells({ cells: [index = '', entry = '', hash = '', value = '', mark = '', from = ''] })}
          {const about = $derived(
            mark === 'copied' ? t('MAPLST_Copied_TT', from) : mark === 'blank' ? t('MAPLST_Blank_TT') : '',
          )}
          <span class="cell muted">{index}</span>
          <span class="cell">
            <span class="kit-cut kit-selectable" {@attach tooltip([entry, about].filter(Boolean).join('\n\n'))}>
              {entry}
            </span>
          </span>
          <span class={['cell', 'hash', { invalid: mark === 'blank', copied: mark === 'copied' }]}>
            <span class="kit-cut" {@attach tooltip([about, t('MAPLST_Hash_TT', value)].filter(Boolean).join('\n\n'))}>
              {hash}
            </span>
          </span>
        {/snippet}
        {#snippet empty()}<EmptyState title={t(search ? 'KIT_No_Matches' : 'MAPLST_No_Entries')} />{/snippet}
      </FileTable>
    </Section>
    <Section title={t('MAPLST_Add_Entry')} tip={t('MAPLST_Add_Entry_About')}>
      <TextField
        value={entry}
        label={t('MAPLST_Column_Path')}
        placeholder="device:/path"
        oncommit={(text) => void (entry = text)}
      />
      <div class="line">
        <Button tip={t('MAPLST_Add_With_Hash_TT')} onclick={() => run(add(path, false))}>
          {t('MAPLST_Add_Entry')}
        </Button>
        <Button tip={t('MAPLST_Add_Blank_TT')} onclick={() => run(add(path, true))}>{t('MAPLST_Add_Blank')}</Button>
      </div>
      {#if told.text && told.path === path}<p role="status">{told.text}</p>{/if}
    </Section>
  {/if}
{/if}

<style>
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .hash {
    font-family: var(--kit-mono);
  }

  .copied {
    color: var(--ImGui_AliasName_Text);
  }

  /* It would grow in height */
  .search {
    display: flex;
    flex: none;
  }
</style>
