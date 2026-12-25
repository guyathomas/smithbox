<!-- Images as textures, with the options for how they are encoded (`TextureImport.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, Section, Select, t } from '$lib/kit'
  import { insertCells, replaceCells, replaceCellsFromFolder } from '../layout/actions'
  import { useLayout } from '../layout/shared.svelte'
  import { noTextureEdit, run, useSettings, useTextures } from '../ui/shared.svelte'
  import { addTextures, replaceFromFolder, replaceTexture, type Place } from '../ui/transfer'

  const textures = useTextures()
  const { api, view, shared } = textures
  const panel = $derived(textures.panel)
  const settings = useSettings()
  const values = $derived(settings.values)
  const place: Place = $derived({ api, view: view.view, shared, settings })

  const formats = resource(() => api.call('texture/import/formats'))
  const formatOptions = $derived([
    { value: '0', label: t('TEXVIEW_TexImport_Format_Keep') },
    ...(formats.value ?? []).map(({ format, label }) => ({ value: `${format}`, label })),
  ])
  const levelOptions = $derived(
    ['Match', 'Full', 'None'].map((mode, index) => ({ value: `${index}`, label: t(`TEXVIEW_TexImport_Mips_${mode}`) })),
  )

  const sizes = $derived(
    ['Image', 'Selected'].map((mode, index) => ({
      value: `${index}`,
      label: t(`TEXVIEW_TexImport_Cell_Size_${mode}`),
    })),
  )
  const answer = useLayout()
  const layout = $derived(answer.value?.layout ?? undefined)
  const selected = $derived(layout?.cells.filter(({ id }) => layout.selected.includes(id)) ?? [])

  const texture = $derived(panel?.texture ?? null)
  const blocked = $derived(noTextureEdit(panel) || shared.importing.running)
  const noTexture = $derived(blocked || (texture ? false : t('TEXVIEW_No_Texture')))
</script>

<div class="page">
  <p>{t('TEXVIEW_TexImport_Hint')}</p>
  {#if typeof blocked === 'string'}<p class="why">{blocked}</p>{/if}

  <Section title={t('TEXVIEW_TexImport_Selected_Header')} tip={t('TEXVIEW_TexImport_Selected_Header_TT')}>
    {#if texture}
      <p>
        {texture.name}: {texture.width} x {texture.height}{texture.format ? `, ${texture.format}` : ''}
      </p>
    {:else}
      <p>{t('TEXVIEW_TexImport_Selected_None')}</p>
    {/if}
  </Section>

  <Section title={t('TEXVIEW_TexImport_Format_Header')} tip={t('TEXVIEW_TexImport_Format_Header_TT')}>
    <Select
      value={`${values.TextureViewerImport_Format ?? 0}`}
      options={formatOptions}
      label={t('TEXVIEW_TexImport_Format_Header')}
      tip={t('TEXVIEW_TexImport_Format_TT')}
      onselect={(value) => settings.set({ TextureViewerImport_Format: Number(value) })}
    />
  </Section>
  <Section title={t('TEXVIEW_TexImport_Mips_Header')} tip={t('TEXVIEW_TexImport_Mips_Header_TT')}>
    <Select
      value={`${values.TextureViewerImport_MipMode ?? 0}`}
      options={levelOptions}
      label={t('TEXVIEW_TexImport_Mips_Header')}
      tip={t('TEXVIEW_TexImport_Mips_TT')}
      onselect={(value) => settings.set({ TextureViewerImport_MipMode: Number(value) })}
    />
  </Section>
  <Section title={t('TEXVIEW_TexImport_Size_Header')} tip={t('TEXVIEW_TexImport_Size_Header_TT')}>
    <Checkbox
      checked={values.TextureViewerImport_MatchSize ?? false}
      tip={t('TEXVIEW_TexImport_Match_Size_TT')}
      onchange={(on) => settings.set({ TextureViewerImport_MatchSize: on })}
    >
      {t('TEXVIEW_TexImport_Match_Size')}
    </Checkbox>
  </Section>

  <Section title={t('TEXVIEW_TexImport_Actions_Header')} tip={t('TEXVIEW_TexImport_Actions_Header_TT')}>
    <div class="actions">
      <Button
        tip={t('TEXVIEW_TexImport_Replace_Selected_TT')}
        disabled={noTexture}
        onclick={() => texture && run(replaceTexture(place, texture.id))}
      >
        {t('TEXVIEW_TexImport_Replace_Selected')}
      </Button>
      <Button
        tip={t('TEXVIEW_TexImport_Add_TT')}
        disabled={blocked}
        onclick={() => panel?.tpf && run(addTextures(place, panel.tpf.id, texture?.id ?? null))}
      >
        {t('TEXVIEW_TexImport_Add')}
      </Button>
      <Button
        tip={t('TEXVIEW_TexImport_Replace_Folder_TT')}
        disabled={blocked}
        onclick={() => panel?.tpf && run(replaceFromFolder(place, panel.tpf.id))}
      >
        {t('TEXVIEW_TexImport_Replace_Folder')}
      </Button>
    </div>
  </Section>

  {#if layout}
    <Section title={t('TEXVIEW_TexImport_Cells_Header')} tip={t('TEXVIEW_TexImport_Cells_Header_TT')}>
      <p>
        {selected.length
          ? t(
              'TEXVIEW_TexImport_Cells_Selected',
              selected.length,
              selected
                .slice(0, 3)
                .map(({ name }) => name)
                .join(', '),
            )
          : t('TEXVIEW_TexImport_Cells_None')}
      </p>
      <div class="actions">
        <Button
          tip={t('TEXVIEW_TexImport_Replace_Cell_TT')}
          disabled={blocked || (selected.length ? false : t('TEXVIEW_TexImport_Cells_None'))}
          onclick={() => run(replaceCells(place))}
        >
          {t('TEXVIEW_TexImport_Replace_Cell')}
        </Button>
        <Button
          tip={t('TEXVIEW_TexImport_Replace_Cells_Folder_TT')}
          disabled={blocked}
          onclick={() => run(replaceCellsFromFolder(place))}
        >
          {t('TEXVIEW_TexImport_Replace_Cells_Folder')}
        </Button>
      </div>
    </Section>
    <Section title={t('TEXVIEW_TexImport_New_Cells_Header')} tip={t('TEXVIEW_TexImport_New_Cells_Header_TT')}>
      <Select
        value={`${values.TextureViewerImport_CellSizeMode ?? 0}`}
        options={sizes}
        label={t('TEXVIEW_TexImport_New_Cells_Header')}
        tip={t('TEXVIEW_TexImport_Cell_Size_TT')}
        onselect={(value) => settings.set({ TextureViewerImport_CellSizeMode: Number(value) })}
      />
      <Checkbox
        checked={values.TextureViewerImport_GrowSheet ?? false}
        tip={t('TEXVIEW_TexImport_Grow_Sheet_TT')}
        onchange={(on) => settings.set({ TextureViewerImport_GrowSheet: on })}
      >
        {t('TEXVIEW_TexImport_Grow_Sheet')}
      </Checkbox>
      <Button
        tip={t('TEXVIEW_TexImport_Insert_Cells_TT')}
        disabled={blocked || (layout.problem === null ? false : t('TEXVIEW_Layout_Read_Only_Parse', layout.problem))}
        onclick={() => run(insertCells(place))}
      >
        {t('TEXVIEW_TexImport_Insert_Cells')}
      </Button>
    </Section>
  {/if}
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
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  .why {
    color: var(--ImGui_Warning_Text_Color);
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
</style>
