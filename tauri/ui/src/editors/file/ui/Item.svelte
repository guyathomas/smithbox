<!-- The shown file: where it is from, what is in it, and how it looks (`FileItemView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import {
    Button,
    EmptyState,
    ErrorPanel,
    IconButton,
    Progress,
    Section,
    t,
    Tree,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { navigate as follow } from '$lib/shell'
  import Exported from './Exported.svelte'
  import Header from './Header.svelte'
  import { action, exportOptions } from './menus'
  import Preview from './Preview.svelte'
  import { run, useFiles, useSettings } from './shared.svelte'

  const files = useFiles()
  const { api, view, answer, shared } = files
  const settings = useSettings()

  const file = $derived(files.state?.file ?? undefined)
  const read = $derived(file?.read ?? undefined)
  const reading = $derived(shared.readingOf(view.view))
  const isExporting = $derived(shared.exporting.running)

  /** The file that Rust still has to read. */
  const unread = $derived(file && !file.read ? file.id : undefined)
  function readNow() {
    void reading.run((options) => api.startTask('file/view/read', { view: view.view }, options))
  }
  $effect(() => {
    if (unread !== undefined) untrack(readNow)
  })

  let entries = $state<ReturnType<typeof Tree>>()
  let textures = $state<ReturnType<typeof VirtualList>>()
  let searches = $state.raw({ entries: { text: '', exact: false }, textures: { text: '', exact: false } })
  // What was searched for in another file
  const shown = $derived(file?.id)
  $effect(() => {
    void shown
    searches = { entries: { text: '', exact: false }, textures: { text: '', exact: false } }
  })

  const opens = $derived(file?.opens ?? undefined)
  /** Only the Texture Editor can show a texture. */
  const opened = $derived(opens && opens.link + (opens.link.endsWith('/') ? (read?.texture ?? '') : ''))
  const isTextures = $derived(opens?.link.startsWith('texture/') ?? false)
  const inTwo = (key: string, label = t(key)) => `${label}\n${t(`${key}_TT`)}`

  const picked = $derived(read?.pickedEntries ?? 0)
  const noEntry = $derived(read?.entry ? isExporting : t('FILE_FileExporter_No_Internal_File_Selected'))
  const noTexture = $derived(read?.texture ? isExporting : t('FILE_FileExporter_No_Texture_Selected'))

  const entryActions = () => [
    action('FILE_FileExporter_Export_Internal_File', () => files.export('Entry'), { disabled: noEntry }),
    action('FILE_FileExporter_Export_Selected_Internal', () => files.export('Entries'), {
      label: t('FILE_FileExporter_Export_Selected_Internal', picked),
      disabled: noEntry,
    }),
  ]
  const entryCog = (): MenuItem[] => [
    ...entryActions(),
    action('FILE_FileExporter_Export_Unpacked', () => files.export('Unpacked'), { disabled: isExporting }),
    '-',
    exportOptions(settings),
  ]
  const openTexture = $derived(t('FILE_Actions_Open_In_Editor', t('FILE_Actions_Editor_Texture')))
  const textureActions = () => [
    action('FILE_FileExporter_Export_Texture_File', () => files.export('Texture'), { disabled: noTexture }),
    action('FILE_Actions_Open_In_Editor', () => opened && follow(opened, api.id), {
      label: openTexture,
      tip: t('FILE_Cog_Open_Texture_TT'),
      disabled: !isTextures || !read?.texture,
    }),
  ]
  const textureCog = (): MenuItem[] => [...textureActions(), '-', exportOptions(settings)]
</script>

{#snippet name({ cells }: ListRow)}<span class="kit-cut">{cells[0] ?? ''}</span>{/snippet}

<div class="page">
  {#if answer.error && !files.state}
    <ErrorPanel error={answer.error} onretry={() => answer.refresh()} />
  {:else if file}
    <Section title={t('FILE_ItemViewer_Main_File_Header')}>
      <div class="about kit-selectable">
        <div>{t('FILE_ItemViewer_MainFile_Name', file.stem)}</div>
        <div>{t('FILE_ItemViewer_MainFile_Path', file.path)}</div>
        <div class={file.origin}>
          {t(
            file.origin === 'Game'
              ? 'FILE_ItemViewer_Source_Vanilla'
              : file.origin === 'Override'
                ? 'FILE_ItemViewer_Source_Override'
                : 'FILE_ItemViewer_Source_Project_Only',
          )}
        </div>
        {#each read?.lines ?? [] as line, index (index)}<div>{line}</div>{/each}
      </div>
      {#if opened}
        <div>
          <Button tip={t('FILE_Actions_Open_In_Editor_TT')} onclick={() => follow(opened, api.id)}>
            {t('FILE_Actions_Open_In_Editor', t(opens!.title))}
          </Button>
        </div>
      {/if}
    </Section>
    {#if reading.running}
      <Progress
        value={reading.info?.progress ?? null}
        label={t('FILE_ItemViewer_Header')}
        message={reading.info?.message || t('FILE_ItemViewer_Loading')}
        oncancel={() => reading.cancel()}
      />
    {:else if reading.error || read?.error}
      <ErrorPanel error={reading.error ?? read?.error} compact />
    {:else if !read}
      <div><Button onclick={readNow}>{t('FILE_Item_Read')}</Button></div>
    {/if}
    {#if read?.hasEntries}
      {const title = $derived(t('FILE_ItemViewer_Binder_File_Header'))}
      <div class="part">
        <Section {title} fill>
          <Header
            {title}
            cog={entryCog}
            onsearch={(text, exact) => (searches = { ...searches, entries: { text, exact } })}
            onleave={() => entries?.focus()}
          >
            <IconButton
              icon="Download"
              label={t('FILE_FileExporter_Export_Selected_Internal', picked)}
              tip={inTwo(
                'FILE_FileExporter_Export_Selected_Internal',
                t('FILE_FileExporter_Export_Selected_Internal', picked),
              )}
              disabled={noEntry}
              onclick={() => files.export('Entries')}
            />
            <IconButton
              icon="Archive"
              label={t('FILE_FileExporter_Export_Unpacked')}
              tip={inTwo('FILE_FileExporter_Export_Unpacked')}
              disabled={isExporting}
              onclick={() => files.export('Unpacked')}
            />
          </Header>
          <div class="list">
            <Tree
              bind:this={entries}
              source="file/entries"
              args={{ view: view.view, ...searches.entries }}
              label={title}
              row={name}
              outdated={files.outdated}
              ontoggle={({ id }, open) => run(api.call('file/view/toggle', { view: view.view, id, open }))}
              menu={(row) => (row ? entryActions() : [])}
            >
              {#snippet empty()}<EmptyState title={t('FILE_List_No_Match')} />{/snippet}
            </Tree>
          </div>
        </Section>
      </div>
    {/if}
    {#if read?.hasTextures}
      {const title = $derived(t('FILE_ItemViewer_Texture_File_Header'))}
      <div class="part">
        <Section {title} fill>
          <Header
            {title}
            cog={textureCog}
            onsearch={(text, exact) => (searches = { ...searches, textures: { text, exact } })}
            onleave={() => textures?.focus()}
          >
            <IconButton
              icon="Download"
              label={t('FILE_FileExporter_Export_Texture_File')}
              tip={inTwo('FILE_FileExporter_Export_Texture_File')}
              disabled={noTexture}
              onclick={() => files.export('Texture')}
            />
            <IconButton
              icon="ExternalLink"
              label={openTexture}
              tip={`${openTexture}\n${t('FILE_Cog_Open_Texture_TT')}`}
              disabled={!isTextures || !read.texture}
              onclick={() => opened && follow(opened, api.id)}
            />
          </Header>
          <div class="list">
            <VirtualList
              bind:this={textures}
              source="file/textures"
              args={{ view: view.view, ...searches.textures }}
              label={title}
              row={name}
              multiple={false}
              outdated={files.outdated}
              menu={(row) => (row ? textureActions() : [])}
            >
              {#snippet empty()}
                <EmptyState title={t(searches.textures.text ? 'FILE_List_No_Match' : 'FILE_List_No_Textures')} />
              {/snippet}
            </VirtualList>
          </div>
        </Section>
      </div>
    {/if}
    {#if read}
      <div class="part">
        <Section title={t('FILE_ItemViewer_Preview_Header')} tip={t('FILE_ItemViewer_Preview_Header_TT')} fill>
          <Preview of={read.preview} />
        </Section>
      </div>
    {/if}
  {:else if files.state}
    <EmptyState title={t('FILE_Item_None')} />
  {/if}
</div>
<Exported {files} />

<style>
  .page {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.4rem;
    overflow: auto;
  }

  .about {
    overflow-wrap: anywhere;
  }

  .Override {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  .ProjectOnly {
    color: var(--ImGui_Vanilla_Added_Text);
  }

  .part {
    display: flex;
    flex: 1 0 14rem;
    flex-direction: column;
    min-height: 0;
  }

  .part > :global(section) {
    flex: 1 1 0;
    min-height: 0;
  }

  .list {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
  }
</style>
