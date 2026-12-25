<!-- The layout of the selected sheet: where it is, its cells, who uses them, and what is wrong with it
     (`LayoutEditor.Window.cs`). -->
<script lang="ts">
  import { Button, ErrorPanel, IconButton, Menu, RangeField, Rows, Section, t, Toolbar, type MenuItem } from '$lib/kit'
  import { useProject } from '$lib/api'
  import type { CellRect, LayoutInfo } from '../../../bindings/ed-texture/layouts'
  import { action, exportFolder } from '../ui/menus'
  import { noTextureEdit, run, useSettings, useTextures } from '../ui/shared.svelte'
  import type { Place } from '../ui/transfer'
  import { addNext, exportCells, replaceCells, replaceCellsFromFolder } from './actions'
  import Cells from './Cells.svelte'
  import Fields from './Fields.svelte'
  import Grid from './Grid.svelte'
  import LowSheet from './LowSheet.svelte'
  import { useLayout } from './shared.svelte'
  import UsedBy from './UsedBy.svelte'

  const textures = useTextures()
  const { view, shared } = textures
  const api = useProject()
  const settings = useSettings()
  const answer = useLayout()
  const look = shared.lookOf(view.view)
  const place: Place = $derived({ api, view: view.view, shared, settings })

  const found = $derived(answer.value)
  const sheet = $derived(found?.sheet)
  const layout = $derived(found?.layout ?? undefined)
  const isEditable = $derived(layout?.problem === null)
  const selected = $derived(layout?.cells.filter(({ id }) => layout.selected.includes(id)) ?? [])

  const create = () => run(api.call('texture/layout/create', { view: view.view }))
  const next = () => run(addNext(place))
  const remove = () => run(api.call('texture/layout/delete', { view: view.view }))
  const replace = () => run(replaceCells(place))
  function show(cells: number[], rect?: CellRect) {
    run(api.call('texture/layout/select', { view: view.view, cells }))
    look.reveal = rect
  }

  /** Why the pixels can't be changed. */
  const noPixels = $derived(noTextureEdit(textures.panel) || shared.importing.running)
  const noCell = $derived(selected.length ? false : t('TEXVIEW_Layout_Selected_None'))
  const noEdit = $derived(!sheet ? t('TEXVIEW_No_Texture') : !isEditable)

  const cog = (): MenuItem[] => [
    action('TEXVIEW_Layout_Create', create, { disabled: !found?.canCreate }),
    action('TEXVIEW_Layout_Add_Next', next, { disabled: noEdit }),
    action('TEXVIEW_Layout_Replace_Cell_Image', replace, {
      disabled: noPixels || noCell,
      tip: t('TEXVIEW_TexImport_Replace_Cell_TT'),
    }),
    '-',
    {
      label: t('TEXVIEW_Layout_Draw_Mode'),
      tip: t('TEXVIEW_Layout_Draw_Mode_TT'),
      disabled: noEdit,
      checked: look.drawing,
      onselect: () => (look.drawing = !look.drawing),
    },
  ]

  const nameOf = (file: string) => file.split(/[\\/]/).pop()!
  function sourceOf({ source, file }: LayoutInfo): string {
    if (source.kind === 'Binder') return t('TEXVIEW_Layout_Source_Binder', source.path, nameOf(file))
    const key = source.kind === 'Project' ? 'TEXVIEW_Layout_Source_Project_Folder' : 'TEXVIEW_Layout_Source_Bundled'
    return t(key, nameOf(file))
  }

  let areChecksOpen = $state(true)
</script>

{#snippet issue(index: number)}
  {const { kind, message, cells } = $derived(layout!.issues[index]!)}
  <button
    type="button"
    class="issue"
    onclick={() => cells.length && show(cells, layout!.cells.find(({ id }) => id === cells[0])?.rect)}
  >
    {t(`TEXVIEW_Layout_Check_${kind}`)}: {message}
  </button>
{/snippet}

{#if answer.error && !found}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if found}
  <div class="page">
    <Toolbar label={t('TEXVIEW_Window_Layout')}>
      <Menu icon="Cogs" label={t('TEXVIEW_List_Options', t('TEXVIEW_Window_Layout'))} items={cog} />
      <IconButton
        icon="Plus"
        label={t('TEXVIEW_Layout_Add_Next')}
        tip={t('TEXVIEW_Layout_Add_Next_TT')}
        disabled={noEdit}
        onclick={next}
      />
      <IconButton
        icon="Pencil"
        label={t('TEXVIEW_Layout_Draw_Mode')}
        tip={t('TEXVIEW_Layout_Draw_Mode_TT')}
        disabled={noEdit}
        pressed={look.drawing}
        onclick={() => (look.drawing = !look.drawing)}
      />
      <IconButton
        icon="Exchange"
        label={t('TEXVIEW_Layout_Replace_Cell_Image')}
        tip={t('TEXVIEW_TexImport_Replace_Cell_TT')}
        disabled={noPixels || noCell}
        onclick={replace}
      />
    </Toolbar>
    {#if !sheet}
      <p>{t('TEXVIEW_Layout_No_Texture')}</p>
    {:else}
      <Section title={t('TEXVIEW_Layout_Source_Header')} tip={t('TEXVIEW_Layout_Source_Header_TT')}>
        {#if layout}
          <p>{sourceOf(layout)}</p>
          <p>{t('TEXVIEW_Layout_Source_Counts', layout.cells.length, sheet.width, sheet.height)}</p>
          {#if layout.unsaved}<p class="unsaved">{t('TEXVIEW_Layout_Modified')}</p>{/if}
          {#if layout.problem !== null}<p>{t('TEXVIEW_Layout_Read_Only_Parse', layout.problem)}</p>{/if}
        {:else}
          <p>{t('TEXVIEW_Layout_None', sheet.name)}</p>
          {#if found.canCreate}
            <Button tip={t('TEXVIEW_Layout_Create_TT')} onclick={create}>{t('TEXVIEW_Layout_Create')}</Button>
          {:else}
            <p>{t('TEXVIEW_Layout_None_No_Binder')}</p>
          {/if}
        {/if}
      </Section>
      {#if layout}
        <Section
          title={t('TEXVIEW_Layout_Selected_Header')}
          tip={[
            t('TEXVIEW_Layout_Selected_Header_TT'),
            ...(isEditable ? [t('TEXVIEW_Layout_Editing_Header_TT')] : []),
          ].join('\n\n')}
        >
          {#if selected[0]}
            {#if selected.length > 1}<p>{t('TEXVIEW_Layout_Selected_Count', selected.length)}</p>{/if}
            <Fields {layout} {selected} />
          {:else}
            <p>{t(isEditable ? 'TEXVIEW_Layout_Selected_None_Editable' : 'TEXVIEW_Layout_Selected_None')}</p>
          {/if}
          {#if isEditable}
            <div class="snap">
              <span>{t('TEXVIEW_Layout_Snap')}</span>
              <RangeField
                value={settings.values.TextureViewerLayout_Snap ?? 1}
                range={{ min: 1, max: 512, perUnit: 1 }}
                label={t('TEXVIEW_Layout_Snap')}
                onchange={(value) => settings.set({ TextureViewerLayout_Snap: value })}
              />
            </div>
          {/if}
        </Section>
        <Section title={t('TEXVIEW_Layout_Actions_Header')} tip={t('TEXVIEW_Layout_Actions_Header_TT')}>
          <div class="actions">
            <Button tip={t('TEXVIEW_Layout_Add_Next_TT')} disabled={noEdit} onclick={next}>
              {t('TEXVIEW_Layout_Add_Next')}
            </Button>
            <Button tip={t('TEXVIEW_Layout_Delete_TT')} disabled={noEdit || noCell} onclick={remove}>
              {t('TEXVIEW_Layout_Delete')}
            </Button>
            <Button
              tip={t('TEXVIEW_Layout_Export_TT', exportFolder(settings))}
              disabled={noCell || shared.exporting.running}
              onclick={() => run(exportCells(place))}
            >
              {t('TEXVIEW_Layout_Export')}
            </Button>
            <Button
              tip={t('TEXVIEW_TexImport_Replace_Cells_Folder_TT')}
              disabled={noPixels}
              onclick={() => run(replaceCellsFromFolder(place))}
            >
              {t('TEXVIEW_TexImport_Replace_Cells_Folder')}
            </Button>
          </div>
        </Section>
        {#if selected[0]}<UsedBy name={selected[0].name} docs={found.docs} />{/if}
        {#if isEditable}<Grid {place} />{/if}
        <LowSheet {layout} texture={sheet.texture} docs={found.docs} {place} onshow={show} />
        <Section
          title={t('TEXVIEW_Layout_Checks_Header', layout.issues.length)}
          tip={t('TEXVIEW_Layout_Checks_Header_TT')}
          bind:open={areChecksOpen}
        >
          {#if !layout.issues.length}
            <p>{t('TEXVIEW_Layout_Checks_None')}</p>
          {:else if areChecksOpen}
            <div class="issues" style:--count={Math.min(layout.issues.length, 8)}>
              <Rows
                count={layout.issues.length}
                row={issue}
                role="group"
                aria-label={t('TEXVIEW_Layout_Checks_Header', layout.issues.length)}
              />
            </div>
          {/if}
        </Section>
        <Cells {layout} onshow={show} />
      {/if}
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    overflow: auto;
    height: 100%;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  .unsaved {
    color: var(--ImGui_TextureEditor_ModifiedFile_Text);
  }

  .snap {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.5rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .issues {
    display: grid;
    height: calc(var(--count) * var(--kit-row));
  }

  .issue {
    overflow: hidden;
    width: 100%;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .issue:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
