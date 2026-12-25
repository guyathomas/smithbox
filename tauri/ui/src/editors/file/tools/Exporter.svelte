<!-- File Exporter: files, what is in them and textures as files in a folder (`FileExporterTool.cs`). How it goes is under the
     item. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, Section, Select, t } from '$lib/kit'
  import type { FileExportWhat } from '../../../bindings/ed-files/export'
  import { SWITCHES, textureTypes } from '../ui/menus'
  import { useFiles, useSettings } from '../ui/shared.svelte'
  import Folder from './Folder.svelte'

  const files = useFiles()
  const { api, shared } = files
  const settings = useSettings()
  const { values } = $derived(settings)

  const directory = $derived(values.ExtractDirectory)
  const folder = resource(() => {
    void directory
    return api.startTask('file/export/folder').done
  })

  const file = $derived(files.state?.file ?? undefined)
  const read = $derived(file?.read ?? undefined)
  const isRunning = $derived(shared.exporting.running)
  const noFile = $derived(file ? false : t('FILE_FileExporter_No_Container_File_Selected'))
  const noEntry = $derived(read?.entry ? false : t('FILE_FileExporter_No_Internal_File_Selected'))

  interface Action {
    what: FileExportWhat
    key: string
    label?: string
    disabled: string | false
  }
  const actions = $derived<Action[]>([
    {
      what: 'Folder',
      key: 'FILE_FileExporter_Export_Folder',
      disabled: files.state?.folder == null && t('FILE_FileExporter_No_Folder_Selected'),
    },
    { what: 'File', key: 'FILE_FileExporter_Export_Container_File', disabled: noFile },
    {
      what: 'Files',
      key: 'FILE_FileExporter_Export_Selected_Files',
      label: t('FILE_FileExporter_Export_Selected_Files', files.state?.picked ?? 0),
      disabled: !files.state?.picked && t('FILE_FileExporter_No_Container_File_Selected'),
    },
    { what: 'Entry', key: 'FILE_FileExporter_Export_Internal_File', disabled: noEntry },
    {
      what: 'Entries',
      key: 'FILE_FileExporter_Export_Selected_Internal',
      label: t('FILE_FileExporter_Export_Selected_Internal', read?.pickedEntries ?? 0),
      disabled: noEntry,
    },
    {
      what: 'Texture',
      key: 'FILE_FileExporter_Export_Texture_File',
      disabled: !read?.texture && t('FILE_FileExporter_No_Texture_Selected'),
    },
    { what: 'Unpacked', key: 'FILE_FileExporter_Export_Unpacked', disabled: noFile },
  ])
</script>

<div class="tool">
  <p>{t('FILE_Exporter_Hint')}</p>
  <Folder
    title={t('FILE_FileExporter_Export_Directory_Header')}
    hint={t('FILE_FileExporter_Export_Dir_Hint')}
    {folder}
    place="file-export"
    pick={{
      label: t('FILE_FileExporter_Set_Export_Dir_Action'),
      tip: t('FILE_FileExporter_Set_Export_Dir_Action_TT'),
      title: t('FILE_FileExporter_Select_Output_Dir'),
    }}
    onchange={(folder) => settings.set({ ExtractDirectory: folder })}
  />
  <Section title={t('FILE_FileExporter_Options_Header')}>
    {#each SWITCHES as [key, text] (key)}
      <Checkbox checked={values[key] ?? false} tip={t(`${text}_TT`)} onchange={(on) => settings.set({ [key]: on })}>
        {t(text)}
      </Checkbox>
    {/each}
    <div class="line">
      <span>{t('FILE_FileExporter_Texture_Format')}</span>
      <Select
        value={`${values.FileBrowser_Export_Texture_Type ?? 0}`}
        options={textureTypes().map((label, index) => ({ value: `${index}`, label }))}
        label={t('FILE_FileExporter_Texture_Format')}
        tip={t('FILE_FileExporter_Texture_Format_TT')}
        onselect={(value) => settings.set({ FileBrowser_Export_Texture_Type: Number(value) })}
      />
    </div>
  </Section>
  <Section title={t('FILE_FileExporter_Actions_Header')}>
    <div class="buttons">
      {#each actions as { what, key, label, disabled } (what)}
        <Button disabled={disabled || isRunning} tip={t(`${key}_TT`)} onclick={() => files.export(what)}>
          {label ?? t(key)}
        </Button>
      {/each}
    </div>
  </Section>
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
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .buttons {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
</style>
