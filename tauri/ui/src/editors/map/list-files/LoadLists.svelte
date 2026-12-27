<!-- What is loaded with the world or stays loaded: the lines of `worldloadlistlist` and `ingamestay` (`LoadListTool.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { CodeTextBox } from '$lib/code-editor'
  import {
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    SearchField,
    Section,
    Select,
    t,
    Tabs,
    TextField,
    type MenuItem,
  } from '$lib/kit'
  import type { MapLoadListEdit, NewMapLoadListLine } from '../../../bindings/ed-maptools/list_files'
  import { item } from '../ui/menus'
  import { run, useMaps } from '../ui/shared.svelte'
  import FileActions from './FileActions.svelte'
  import { choicesOf, ofFiles, openFiles } from './files.svelte'
  import FileTable from './FileTable.svelte'

  const { api, view } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))
  const { search, exact, hideBlank } = $derived(choices.loadList)
  let tab = $state('Entries')

  const files = ofFiles(
    api,
    () => view.view,
    async () => {
      await openFiles(api, 'LoadLists')
      return api.call('map/load-lists/files')
    },
  )
  const file = $derived(files.value?.find(({ path }) => path === choices.loadList.path) ?? files.value?.[0])
  const path = $derived(file?.path ?? '')
  const text = ofFiles(
    api,
    () => view.view,
    () =>
      tab === 'Text' && file && !file.error
        ? api.call('map/load-lists/text', { path: file.path })
        : Promise.resolve(null),
  )

  const columns = $derived([
    { id: 'line', label: t('MAPLST_Column_Line'), share: 0.14 },
    { id: 'enabled', label: t('MAPLST_Column_Loaded'), share: 0.18 },
    { id: 'path', label: t('MAPLST_Column_Path'), share: 0.5 },
    { id: 'comment', label: t('MAPLST_Column_Comment'), share: 0.35 },
  ])

  const edit = (edit: MapLoadListEdit, of = path) =>
    api.call('map/load-lists/edit', { view: view.view, path: of, edit })
  const insert = (what: NewMapLoadListLine, at: number | null = null) => run(edit({ kind: 'Insert', at, what }))

  function menu({ id: line }: ListRow): MenuItem[] {
    return [
      item('MAPLST_Insert_Above', () => insert('Entry', line)),
      item('MAPLST_Insert_Below', () => insert('Entry', line + 1)),
      item('MAPLST_Insert_Comment_Below', () => insert('Comment', line + 1)),
      item('MAPLST_Insert_Blank_Below', () => insert('Blank', line + 1)),
      '-',
      item('MAPLST_Duplicate', () => run(edit({ kind: 'Duplicate', line }))),
      item('MAPLST_Move_Up', () => run(edit({ kind: 'Move', line, down: false }))),
      item('MAPLST_Move_Down', () => run(edit({ kind: 'Move', line, down: true }))),
      '-',
      item('MAPLST_Delete', () => run(edit({ kind: 'Delete', line })), { danger: true }),
    ]
  }
</script>

<p>{t('MAPLST_Load_Lists_About')}</p>
{#if files.error && !files.value}
  <ErrorPanel error={files.error} onretry={files.refresh} />
{:else if file}
  <Section title={t('MAPLST_File')}>
    <div class="line">
      <Select
        value={path}
        label={t('MAPLST_File')}
        options={(files.value ?? []).map(({ path, unsaved }) => ({ value: path, label: unsaved ? `${path} *` : path }))}
        onselect={(path) => void (choices.loadList = { ...choices.loadList, path })}
      />
    </div>
    <FileActions kind="LoadLists" {path} unsaved={file.unsaved} />
  </Section>
  {#if file.error}
    <p role="alert">{t('MAPLST_Unreadable', file.error)}</p>
  {:else}
    <Tabs
      label={t('MAPLST_Entries')}
      tabs={[
        { id: 'Entries', label: t('MAPLST_Entries') },
        { id: 'Text', label: t('MAPLST_Raw_Text') },
      ]}
      bind:selected={tab}
    >
      {#snippet children(tab)}
        <div class="tab">
          {#if tab === 'Entries'}
            <Checkbox
              checked={hideBlank}
              tip={t('MAPLST_Hide_Blank_TT')}
              onchange={(hideBlank) => void (choices.loadList = { ...choices.loadList, hideBlank })}
            >
              {t('MAPLST_Hide_Blank')}
            </Checkbox>
            <div class="search">
              <SearchField
                value={search}
                {exact}
                onfilter={(search, exact) => void (choices.loadList = { ...choices.loadList, search, exact })}
              />
            </div>
            <FileTable
              source="map/load-list"
              args={{ path, search, exact, hideBlank }}
              label={t('MAPLST_Entries')}
              {columns}
              {menu}
            >
              {#snippet cells({ id: line, cells: [number = '', kind = '', entry = '', comment = ''] })}
                {const target = $derived({ path, line })}
                <span class="cell muted">{number}</span>
                <span class="cell">
                  {#if kind === 'entry' || kind === 'disabled'}
                    <Checkbox
                      checked={kind === 'entry'}
                      label={`${t('MAPLST_Column_Loaded')}: ${number}`}
                      tip={t(kind === 'entry' ? 'MAPLST_Loaded_TT' : 'MAPLST_Not_Loaded_TT')}
                      onchange={(enabled) => run(edit({ kind: 'Enable', line, enabled }))}
                    />
                  {/if}
                </span>
                <span class="cell">
                  {#if kind === 'disabled'}
                    <span class="kit-cut kit-selectable muted">{comment}</span>
                  {:else if kind !== 'comment'}
                    <TextField
                      value={entry}
                      {target}
                      label={`${t('MAPLST_Column_Path')}: ${number}`}
                      placeholder="device:/path"
                      oncommit={(text, { path, line }) => edit({ kind: 'Path', line, text }, path)}
                    />
                  {/if}
                </span>
                <span class="cell">
                  {#if kind !== 'disabled'}
                    <TextField
                      value={comment}
                      {target}
                      label={`${t('MAPLST_Column_Comment')}: ${number}`}
                      placeholder="#"
                      oncommit={(text, { path, line }) => edit({ kind: 'Comment', line, text }, path)}
                    />
                  {/if}
                </span>
              {/snippet}
              {#snippet empty()}<EmptyState title={t(search ? 'KIT_No_Matches' : 'MAPLST_No_Entries')} />{/snippet}
            </FileTable>
            <div class="buttons">
              <Button tip={t('MAPLST_Add_Line_TT')} onclick={() => insert('Entry')}>{t('MAPLST_Add_Entry')}</Button>
              <Button tip={t('MAPLST_Add_Comment_TT')} onclick={() => insert('Comment')}>
                {t('MAPLST_Add_Comment')}
              </Button>
            </div>
          {:else}
            <p>{t('MAPLST_Raw_Text_About')}</p>
            {#if text.value != null}
              <div class="text">
                <CodeTextBox
                  value={text.value}
                  target={path}
                  label={t('MAPLST_Raw_Text')}
                  lineNumbers
                  oncommit={(text, path) => edit({ kind: 'Text', text }, path)}
                />
              </div>
            {/if}
          {/if}
        </div>
      {/snippet}
    </Tabs>
  {/if}
{:else if files.value}
  <p>{t('MAPLST_No_Files')}</p>
{/if}

<style>
  .line {
    display: flex;
  }

  .tab {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.4rem;
    padding-top: 0.4rem;
  }

  .text {
    display: flex;
    flex: 1 0 20rem;
    flex-direction: column;
    min-height: 0;
  }

  .buttons {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  /* It would grow in height */
  .search {
    display: flex;
    flex: none;
  }
</style>
