<!-- Where and how textures are exported, for the menus of the lists too (`TextureExport.cs`). -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, Checkbox, Section, Select, t, TextField } from '$lib/kit'
  import { run, useSettings, useTextures } from '../ui/shared.svelte'
  import { exportTextures, pickExportFolder } from '../ui/transfer'

  const textures = useTextures()
  const { api, view, shared } = textures
  const settings = useSettings()
  const values = $derived(settings.values)
  const folder = $derived(values.TextureViewerToolbar_ExportTextureLocation ?? '')
  const texture = $derived(textures.panel?.view.texture ?? null)

  /** In the order of their numbers in the settings. */
  const types = ['DDS', 'PNG', 'BMP', 'TGA', 'TIFF', 'JPEG', 'WEBP']
  const options = $derived(
    types.map((type, index) => ({ value: `${index}`, label: t(`TEXVIEW_TexExport_Type_${type}`) })),
  )
  const switches = [
    ['TextureViewerToolbar_ExportTexture_IncludeFolder', 'TEXVIEW_TexExport_Checkbox_Include_Container_Folder'],
    ['TextureViewerToolbar_ExportTexture_DisplayConfirm', 'TEXVIEW_TexExport_Checkbox_Display_Export_Confirm'],
  ] as const
</script>

<div class="page">
  <p>{t('TEXVIEW_TexExport_Header_Data_Export_Hint')}</p>
  <Section title={t('TEXVIEW_Export_Folder')}>
    <TextField
      value={folder}
      label={t('TEXVIEW_Export_Folder')}
      placeholder={t('TEXVIEW_Export_Asks_Folder')}
      oncommit={(text) => settings.set({ TextureViewerToolbar_ExportTextureLocation: text.trim() })}
    />
  </Section>
  <Section title={t('TEXVIEW_TexExport_Header_Export_File_Type')}>
    <Select
      value={`${values.TextureViewerToolbar_ExportTextureType ?? 0}`}
      {options}
      label={t('TEXVIEW_TexExport_Header_Export_File_Type')}
      tip={t('TEXVIEW_TexExport_Export_Type_Select_TT')}
      onselect={(value) => settings.set({ TextureViewerToolbar_ExportTextureType: Number(value) })}
    />
  </Section>
  <Section title={t('TEXVIEW_TexExport_Header_Options')}>
    {#each switches as [key, text] (key)}
      <Checkbox checked={values[key] ?? false} tip={t(`${text}_TT`)} onchange={(on) => settings.set({ [key]: on })}>
        {t(text)}
      </Checkbox>
    {/each}
  </Section>
  <Section title={t('TEXVIEW_TexExport_Header_Actions')}>
    <div class="actions">
      <Button
        tip={t('TEXVIEW_TexExport_Action_Select_Export_Folder_TT')}
        onclick={() => run(pickExportFolder({ settings }))}
      >
        {t('TEXVIEW_TexExport_Action_Select_Export_Folder')}
      </Button>
      <Button
        tip={t('TEXVIEW_TexExport_Action_Open_Export_Folder_TT')}
        disabled={folder ? false : t('TEXVIEW_TexExport_Log_Export_Dir_Not_Set')}
        onclick={() => run(platform.openFolder(folder))}
      >
        {t('TEXVIEW_TexExport_Action_Open_Export_Folder')}
      </Button>
      <Button
        tip={t('TEXVIEW_TexExport_Action_Export_Texture_TT')}
        disabled={texture === null ? t('TEXVIEW_No_Texture') : false}
        onclick={() =>
          texture !== null &&
          run(
            exportTextures({ api, view: view.view, shared, settings }, { kind: 'Viewed', texture, overwrite: false }),
          )}
      >
        {t('TEXVIEW_TexExport_Action_Export_Texture')}
      </Button>
    </div>
  </Section>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
</style>
