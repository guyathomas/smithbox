<!-- Every file of the game and the project, by folder (`FileListView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { platform, resource, type ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, tooltip, Tree, VanillaMark, type MenuItem } from '$lib/kit'
  import { defineMenus, Job, navigate as follow } from '$lib/shell'
  import Bookmarks from './Bookmarks.svelte'
  import Header from './Header.svelte'
  import { action, exportOptions } from './menus'
  import { copyText, isOf, run, useFiles, useSettings } from './shared.svelte'

  const files = useFiles()
  const { api, view, answer, shared } = files
  const settings = useSettings()
  const title = $derived(t('FILE_FileList_Header'))
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })
  /** Only the files of the project. */
  let own = $state(false)

  const file = $derived(files.state?.file ?? undefined)
  const folder = $derived(files.state?.folder ?? undefined)
  const picked = $derived(files.state?.picked ?? 0)
  const isExporting = $derived(shared.exporting.running)

  $effect(() => view.describe(file?.name ?? ''))

  const bookmarks = resource(() => api.call('file/bookmarks'), {
    outdated: (event) => isOf(event, api.id, view.view),
  })

  // Which files the project has can have changed while another editor was shown, as after a save
  const updating = new Job()
  const isCurrent = $derived(view.current)
  $effect(() => {
    if (isCurrent) untrack(() => updating.running || update(false))
  })
  const update = (scan: boolean) => void updating.run((options) => api.startTask('file/update', scan, options))

  /** The row to scroll to: the last one that a link or a button went to, or else the shown file. */
  let target = $state<number>()
  const shown = $derived(file?.id)
  $effect(() => {
    target = shown
  })
  const reveal = $derived(files.state?.reveal ? JSON.stringify(files.state.reveal) : undefined)
  $effect(() => {
    if (!reveal) return
    const { id } = JSON.parse(reveal) as { id: number }
    target = id
    // Again to the same one
    untrack(() => void list?.reveal(id))
  })

  const isOnDisk = $derived(file?.read?.isOnDisk ?? false)
  const none = $derived(file ? false : t('FILE_FileExporter_No_Container_File_Selected'))
  const opened = $derived(
    file?.opens ? file.opens.link + (file.opens.link.endsWith('/') ? (file.read?.texture ?? '') : '') : undefined,
  )
  const openLabel = (editor?: string) => t('FILE_Actions_Open_In_Editor', t(editor ?? 'FILE_Cog_Editor'))
  const toggleBookmark = (path: string) => run(api.startTask('file/bookmark/toggle', path).done)
  const showOnDisk = (path: string) => run(api.startTask('file/show-on-disk', path).done)
  const copyToProject = (path: string) => run(api.startTask('file/copy-to-project', path).done)
  const revealShown = () => run(api.call('file/view/reveal', { view: view.view }))
  const bookmarkKey = (isMarked: boolean) => (isMarked ? 'FILE_Bookmarks_Remove' : 'FILE_Bookmarks_Add')
  const inTwo = (key: string, label = t(key)) => `${label}\n${t(`${key}_TT`)}`

  function cog(): MenuItem[] {
    const path = file?.path ?? ''
    return [
      action('FILE_Actions_Open_In_Editor', () => opened && follow(opened, api.id), {
        label: openLabel(file?.opens?.title),
        disabled: !opened,
      }),
      action('FILE_Actions_Copy_To_Project', () => copyToProject(path), { disabled: file?.origin !== 'Game' }),
      action('FILE_FileExporter_Export_Selected_Files', () => files.export('Files'), {
        label: t('FILE_FileExporter_Export_Selected_Files', picked),
        disabled: !picked || isExporting,
      }),
      action('FILE_FileExporter_Export_Folder', () => files.export('Folder'), {
        disabled: folder === undefined ? t('FILE_FileExporter_No_Folder_Selected') : isExporting,
      }),
      action('FILE_Actions_Show_In_Explorer', () => showOnDisk(path), { disabled: !isOnDisk }),
      action(bookmarkKey(!!file?.bookmarked), () => toggleBookmark(path), {
        disabled: none,
        tip: t('FILE_Cog_Bookmark_TT'),
      }),
      action('FILE_Actions_Copy_Path', () => copyText(path), { disabled: none, tip: null }),
      action('FILE_Actions_Copy_Name', () => copyText(file?.name ?? ''), { disabled: none, tip: null }),
      action('FILE_Cog_Reveal_Selected', revealShown, { disabled: none, tip: t('FILE_FileList_Reveal_TT') }),
      action('FILE_FileBrowser_Refresh_File_List', () => update(true), { disabled: updating.running }),
      '-',
      {
        label: t('FILE_FileList_Project_Files_Only'),
        tip: t('FILE_FileList_Project_Files_Only_TT'),
        checked: own,
        onselect: () => (own = !own),
      },
      '-',
      exportOptions(settings),
    ]
  }

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row?.cells.length) return []
    const [name = '', path = '', isFolder, isMarked, isThere, editor, link] = row.cells
    const place = isFolder ? `${path}/`.replace('//', '/') : path
    const bookmark = action(bookmarkKey(!!isMarked), () => toggleBookmark(place), { tip: null })
    const show = action('FILE_Actions_Show_In_Explorer', () => showOnDisk(place), { disabled: !isThere })
    const copyPath = action('FILE_Actions_Copy_Path', () => copyText(path), { tip: null })
    if (isFolder) {
      // The row was selected when the menu opened
      const exportFolder = action('FILE_Actions_Export_Folder', () => files.export('Folder'), {
        tip: t('FILE_FileExporter_Export_Folder_TT'),
        disabled: isExporting,
      })
      return [copyPath, bookmark, '-', exportFolder, show]
    }
    const open = action('FILE_Actions_Open_In_Editor', () => follow(link!, api.id), { label: openLabel(editor) })
    return [
      ...(link ? [open, '-' as const] : []),
      copyPath,
      action('FILE_Actions_Copy_Name', () => copyText(name), { tip: null }),
      bookmark,
      '-',
      action('FILE_Actions_Copy_To_Project', () => copyToProject(path), { disabled: row.vanilla !== 'None' }),
      action('FILE_Actions_Export', () => files.export('File', path), { disabled: isExporting }),
      show,
    ]
  }

  const openRoot = async (of: 'game' | 'project') => platform.openFolder((await api.call('file/roots'))[of])
  defineMenus({
    editor: 'file',
    file: () => [
      action('FILE_FileBrowser_View_Game_Directory', () => run(openRoot('game'))),
      action('FILE_FileBrowser_View_Project_Directory', () => run(openRoot('project'))),
      '-',
      action('FILE_FileBrowser_Refresh_File_List', () => update(true), { disabled: updating.running }),
    ],
  })

  /** The folders of the shown file, each with its path. */
  const crumbs = $derived.by(() => {
    const parts = (file?.path ?? '').split('/').slice(1, -1)
    return ['/', ...parts].map((name, index) => ({ name, path: `/${parts.slice(0, index).join('/')}/` }))
  })
  const go = (path: string) =>
    run(api.call('file/view/go', { view: view.view, path: path.replace('//', '/'), key: null }))
</script>

{#snippet row({ cells, vanilla }: ListRow)}
  <span class="kit-cut"><VanillaMark status={vanilla}>{cells[0] ?? ''}</VanillaMark></span>
{/snippet}

{#if answer.error && !files.state}
  <ErrorPanel error={answer.error} onretry={() => answer.refresh()} />
{:else}
  <div class="page">
    <Header {title} {cog} onsearch={(text, exact) => (search = { text, exact })} onleave={() => list?.focus()}>
      <IconButton
        icon="Crosshairs"
        label={t('FILE_Cog_Reveal_Selected')}
        tip={t('FILE_FileList_Reveal_TT')}
        disabled={none}
        onclick={revealShown}
      />
      <IconButton
        icon="ExternalLink"
        label={openLabel(file?.opens?.title)}
        tip={inTwo('FILE_Actions_Open_In_Editor', openLabel(file?.opens?.title))}
        disabled={!opened}
        onclick={() => opened && follow(opened, api.id)}
      />
      <IconButton
        icon="SignIn"
        label={t('FILE_Actions_Copy_To_Project')}
        tip={inTwo('FILE_Actions_Copy_To_Project')}
        disabled={file?.origin !== 'Game'}
        onclick={() => file && copyToProject(file.path)}
      />
      <IconButton
        icon="Download"
        label={t('FILE_FileExporter_Export_Selected_Files', picked)}
        tip={inTwo('FILE_FileExporter_Export_Selected_Files', t('FILE_FileExporter_Export_Selected_Files', picked))}
        disabled={!picked || isExporting}
        onclick={() => files.export('Files')}
      />
      <IconButton
        icon="FolderOpen"
        label={t('FILE_Actions_Show_In_Explorer')}
        tip={inTwo('FILE_Actions_Show_In_Explorer')}
        disabled={!isOnDisk}
        onclick={() => file && showOnDisk(file.path)}
      />
      <IconButton
        icon={file?.bookmarked ? 'Bookmark' : 'BookmarkO'}
        label={t(bookmarkKey(!!file?.bookmarked))}
        tip={`${t(bookmarkKey(!!file?.bookmarked))}\n${t('FILE_Cog_Bookmark_TT')}`}
        disabled={none}
        onclick={() => file && toggleBookmark(file.path)}
      />
      <IconButton
        icon="Refresh"
        label={t('FILE_FileBrowser_Refresh_File_List')}
        tip={inTwo('FILE_FileBrowser_Refresh_File_List')}
        disabled={updating.running}
        onclick={() => update(true)}
      />
    </Header>
    {#if updating.error}<ErrorPanel error={updating.error} compact onretry={() => update(true)} />{/if}
    <div class="legend">
      <span class="override" {@attach tooltip(t('FILE_FileList_Legend_Override_TT'))}>
        {t('FILE_FileList_Legend_Override')}
      </span>
      <span class="added" {@attach tooltip(t('FILE_FileList_Legend_Project_Only_TT'))}>
        {t('FILE_FileList_Legend_Project_Only')}
      </span>
    </div>
    {#if bookmarks.value?.length}
      <Bookmarks
        paths={bookmarks.value}
        onopen={(path) => run(api.call('file/bookmark/go', { view: view.view, path }))}
        onremove={toggleBookmark}
      />
    {/if}
    {#if file}
      <nav aria-label={t('FILE_List_Folders')}>
        {#each crumbs as { name, path } (path)}
          <button type="button" onclick={() => go(path)}>{name}</button><span class="muted">&gt;</span>
        {/each}
        <span>{file.name}</span>
      </nav>
    {/if}
    <div class="list">
      <Tree
        bind:this={list}
        source="file/tree"
        args={{ view: view.view, ...search, own }}
        label={title}
        {row}
        active={target}
        outdated={files.outdated}
        ontoggle={({ id }, open) => run(api.call('file/view/toggle', { view: view.view, id, open }))}
        {menu}
      >
        {#snippet empty()}<EmptyState title={t(search.text ? 'FILE_List_No_Match' : 'FILE_List_Empty')} />{/snippet}
      </Tree>
    </div>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .legend {
    display: flex;
    gap: 0.7rem;
    padding: 0 0.4rem 0.2rem;
  }

  .override {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  .added {
    color: var(--ImGui_Vanilla_Added_Text);
  }

  .muted {
    color: var(--kit-muted);
  }

  nav {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.2rem;
    padding: 0.1rem 0.4rem 0.2rem;
    overflow-wrap: anywhere;
  }

  nav button {
    padding: 0 0.25rem;
    border: none;
    border-radius: 0.2rem;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  nav button:hover {
    background: var(--ImGui_ButtonHovered);
  }

  .list {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
  }
</style>
