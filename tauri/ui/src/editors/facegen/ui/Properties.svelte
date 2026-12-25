<!-- The fields of the shown face, in the groups of the character creator (`FacePropertiesView.cs`). -->
<script lang="ts">
  import type { PropertyRow } from '$lib/api'
  import {
    ContextMenu,
    EmptyState,
    ErrorPanel,
    IconButton,
    Menu,
    SearchField,
    t,
    TextField,
    tooltip,
    type MenuItem,
  } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate, settingsOf } from '$lib/shell'
  import { history, randomiseText, run, useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api, answer, state: kept } = faces
  const panel = $derived(faces.panel)
  const face = $derived(panel?.face ?? null)
  const target = $derived(face && { source: 'facegen/face', objects: [face.row], view: 0 })
  const settings = settingsOf(['FaceGenEditor_Show_Internal_Names'])
  const internal = $derived(settings.values.FaceGenEditor_Show_Internal_Names ?? false)

  const count = $derived(panel?.selected.length ?? 0)
  const randomTip = $derived(t('FACEGEN_Properties_Randomise_TT', randomiseText(count)))
  const revertTip = $derived(
    t(face?.isNew ? 'FACEGEN_Properties_Revert_No_Vanilla_TT' : 'FACEGEN_Properties_Revert_TT'),
  )
  const revert = async () => face && api.call('param/row/reset', { view: 0, rows: [face.row] })

  const options = (): MenuItem[] => [
    { label: randomiseText(count), tip: randomTip, onselect: () => run(faces.randomise()) },
    {
      label: t('FACEGEN_Properties_Revert'),
      tip: revertTip,
      disabled: face?.isNew,
      onselect: () => run(revert()),
    },
    '-',
    {
      label: t('FACEGEN_Properties_Show_Internal_Names'),
      tip: t('FACEGEN_Properties_Show_Internal_Names_TT'),
      checked: internal,
      onselect: () => settings.set({ FaceGenEditor_Show_Internal_Names: !internal }),
    },
  ]

  const openItem = (): MenuItem => ({
    label: t('FACEGEN_Open_In_Param_Editor'),
    onselect: () => panel?.face && faces.openInParams(panel.paramName, panel.face.id),
  })

  function menu(row: PropertyRow): MenuItem[] {
    if (!panel || !face) return []
    const mine = face.row
    if (row.widget.kind === 'Group') {
      const { copied, selected } = panel
      const paste = (rows: number[]) => run(api.call('facegen/group/paste', { rows }))
      return [
        {
          label: t('FACEGEN_Group_Copy'),
          tip: t('FACEGEN_Group_Copy_TT'),
          onselect: () => run(api.call('facegen/group/copy', { row: mine, path: row.path })),
        },
        {
          label: t('FACEGEN_Group_Paste', copied?.title ?? ''),
          tip:
            copied && copied.param !== panel.paramName
              ? t('FACEGEN_Group_Paste_Other_Param_TT', copied.param)
              : t('FACEGEN_Group_Paste_TT'),
          disabled: !copied,
          onselect: () => paste([mine]),
        },
        ...(selected.length > 1
          ? [
              {
                label: t('FACEGEN_Group_Paste_Selected', copied?.title ?? '', selected.length),
                disabled: !copied,
                onselect: () => paste(selected),
              },
            ]
          : []),
      ]
    }
    const { widget } = row
    if (widget.kind !== 'Custom') return [openItem()]
    const { neutral } = widget.data as { neutral: number }
    const edit = { kind: 'Set' as const, path: row.path, text: [String(neutral)] }
    return [
      {
        label: t('FACEGEN_Value_Reset_Neutral', neutral),
        onselect: () =>
          run(api.call('props/edit', { target: { source: 'facegen/face', objects: [mine] }, history, edit })),
      },
      openItem(),
    ]
  }
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !face}
  <EmptyState title={t('FACEGEN_Properties_No_Face')} />
{:else if panel && face && target}
  <div class="page">
    <div class="head">
      <ContextMenu items={() => [openItem()]} label={face.label}>
        <span class="label" {@attach tooltip(t('FACEGEN_Properties_Row_TT'))}>{panel.paramName}: {face.label}</span>
      </ContextMenu>
      <TextField
        value={face.name}
        target={face.row}
        label={t('FACEGEN_Properties_Name_Hint')}
        placeholder={t('FACEGEN_Properties_Name_Hint')}
        oncommit={(name, row) => api.call('param/row/rename', { view: 0, rows: [row], name })}
      />
      <span class="muted">
        <span {@attach tooltip({ text: t('FACEGEN_Properties_Stores_TT'), wide: true })}>
          {t(panel.storesModes ? 'FACEGEN_Properties_Stores_Modes' : 'FACEGEN_Properties_Stores_Controls')}
        </span>
        {#if face.isNew}
          <span {@attach tooltip(t('FACEGEN_Properties_No_Vanilla_TT'))}>{t('FACEGEN_Properties_No_Vanilla')}</span>
        {/if}
      </span>
    </div>
    <div class="top">
      <Menu icon="Cogs" label={t('FACEGEN_Properties_Options')} items={options} />
      <div class="search">
        <SearchField
          value={panel.search}
          exact={panel.exact}
          onfilter={(text, exact) => api.call('facegen/search', { text, exact })}
          placeholder={t('FACEGEN_Properties_Filter_Hint')}
          label={t('FACEGEN_Properties_Filter_Hint')}
        />
      </div>
      <IconButton icon="Random" label={randomiseText(count)} tip={randomTip} onclick={faces.randomise} />
      <IconButton
        icon="Undo"
        label={t('FACEGEN_Properties_Revert')}
        tip={revertTip}
        disabled={face.isNew}
        onclick={revert}
      />
    </div>
    <div class="grid">
      <PropertyGrid
        {target}
        {history}
        {menu}
        bind:open={kept.closed}
        label={t('FACEGEN_Window_Properties')}
        onnavigate={(command) => run(navigate(command, api.id))}
        outdated={(event) =>
          event.kind === 'view-changed' &&
          event.project === api.id &&
          event.editor === 'facegen' &&
          event.change === 'Filter'}
      />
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

  .head {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.4rem 0.4rem 0;
  }

  .label {
    color: var(--ImGui_AliasName_Text);
    overflow-wrap: anywhere;
  }

  .muted {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    color: var(--kit-muted);
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem 0.4rem;
  }

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .grid {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    border-top: 1px solid var(--kit-line);
  }
</style>
