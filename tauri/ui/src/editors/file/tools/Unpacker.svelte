<!-- File Unpacker: the files of the game's archives as loose files, and removing them again (`FileUnpackerTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, confirm, ErrorPanel, Progress, RangeField, Section, t } from '$lib/kit'
  import { run, useFiles, useSettings } from '../ui/shared.svelte'
  import Folder from './Folder.svelte'

  const files = useFiles()
  const { api, shared } = files
  const settings = useSettings()
  const job = $derived(shared.unpacking)

  const directory = $derived(settings.values.UnpackDirectory)
  const folder = resource(() => {
    void directory
    return api.startTask('file/unpack/folder').done
  })
  const folders = resource(() => api.call('file/unpack/folders'))
  const state = resource(() => {
    void job.round
    return api.call('file/unpack/state')
  })
  const chosen = $derived((folders.value ?? []).filter(({ name }) => !shared.leftOut.has(name)))
  const failed = $derived(state.value?.failed ?? [])

  const RANGE = { min: 1, max: 32, step: 1 }

  function turn(name: string, on: boolean) {
    if (on) shared.leftOut.delete(name)
    else shared.leftOut.add(name)
  }
  const turnAll = (on: boolean) => folders.value?.forEach(({ name }) => turn(name, on))

  const unpack = () =>
    void job.run((options) => api.startTask('file/unpack', { folders: chosen.map(({ name }) => name) }, options))
  async function remove() {
    const text = await api.startTask('file/unpack/question').done
    const title = t('FILE_FileUnpacker_Delete')
    if (await confirm({ title, text, accept: title, danger: true }))
      void job.run((options) => api.startTask('file/unpack/delete', null, options))
  }
</script>

<div class="tool">
  <p>{t('FILE_FileUnpacker_Hint')}</p>
  <Folder
    title={t('FILE_FileUnpacker_Unpack_Dir_Header')}
    tip={t('FILE_FileUnpacker_Unpack_Dir_Header_TT')}
    hint={t('FILE_FileUnpacker_Unpack_Hint')}
    {folder}
    place="file-unpack"
    disabled={job.running}
    pick={{
      label: t('FILE_FileUnpacker_Set_Unpack_Dir'),
      tip: t('FILE_FileUnpacker_Set_Unpack_Dir_TT'),
      title: t('FILE_FileUnpacker_Select_Unpack_Dir'),
    }}
    onchange={(folder) => settings.set({ UnpackDirectory: folder })}
  />
  <Section title={t('FILE_FileUnpacker_Threads')} tip={t('FILE_FileUnpacker_Threads_TT')}>
    <RangeField
      value={settings.values.FileBrowser_Unpack_Threads ?? 6}
      range={RANGE}
      label={t('FILE_FileUnpacker_Threads')}
      onchange={(threads) => settings.set({ FileBrowser_Unpack_Threads: threads })}
    />
  </Section>
  <Section title={t('FILE_FileUnpacker_Actions_Header')}>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('FILE_Tools_File_Unpacker_Header')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {:else}
      <div class="buttons">
        <Button primary disabled={!chosen.length} tip={t('FILE_FileUnpacker_Unpack_TT')} onclick={unpack}>
          {t('FILE_FileUnpacker_Unpack')}
        </Button>
        <Button tip={t('FILE_FileUnpacker_Delete_TT')} onclick={() => run(remove())}>
          {t('FILE_FileUnpacker_Delete')}
        </Button>
      </div>
    {/if}
    {#if job.error}<ErrorPanel error={job.error} compact />{/if}
    {#if !job.running && state.value?.summary}<p role="status">{state.value.summary}</p>{/if}
  </Section>
  <Section title={t('FILE_FileUnpacker_Selective_Unpack_Header')}>
    <div class="buttons">
      <Button tip={t('FILE_FileUnpacker_Selective_Select_All_TT')} onclick={() => turnAll(true)}>
        {t('FILE_FileUnpacker_Selective_Select_All')}
      </Button>
      <Button tip={t('FILE_FileUnpacker_Selective_Select_None_TT')} onclick={() => turnAll(false)}>
        {t('FILE_FileUnpacker_Selective_Select_None')}
      </Button>
    </div>
    {#if folders.error}<ErrorPanel error={folders.error} compact />{/if}
    <div class="folders" role="group" aria-label={t('FILE_FileUnpacker_Selective_Unpack_Header')}>
      {#each folders.value ?? [] as { name, files } (name)}
        <Checkbox checked={!shared.leftOut.has(name)} onchange={(on) => turn(name, on)}>
          {name === '/' ? t('FILE_FileUnpacker_Root_Files') : name} <span class="muted">({files})</span>
        </Checkbox>
      {/each}
    </div>
  </Section>
  {#if !job.running && failed.length}
    <Section title={t('FILE_FileUnpacker_Failed_Unpack_Header')}>
      <ul>
        {#each failed.slice(0, 200) as { path, error } (path)}
          <li><span class="path">{path}</span> {error}</li>
        {/each}
      </ul>
      {#if failed.length > 200}<p>{t('FILE_Unpack_More_Failed', failed.length - 200)}</p>{/if}
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .folders {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  ul {
    max-height: 20rem;
    margin: 0;
    padding-left: 1.2rem;
    overflow: auto;
  }

  li {
    overflow-wrap: anywhere;
  }

  .path {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
