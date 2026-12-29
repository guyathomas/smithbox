<!-- The fields of the row that is active in this view, or of the stay param it shows. -->
<script lang="ts">
  import { callApp, platform, resource, useProject, type Event, type HistoryId, type PropertyRow } from '$lib/api'
  import { EmptyState, ErrorPanel, Icon, IconButton, look, Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { FieldsPanel } from '../../../bindings/ed-param/ui_fields'
  import FieldInformation from './FieldInformation.svelte'
  import { PropertyGrid } from '$lib/props'
  import { defineShortcuts, keyText, navigate, report, useView } from '$lib/shell'
  import { setNameTarget } from '../data_transfer/state.svelte'
  import Placement from '../map_links/Placement.svelte'
  import RandomAppear from '../map_links/RandomAppear.svelte'
  import Distribution from '../references/Distribution.svelte'
  import Graph from '../references/Graph.svelte'
  import Autofill from '../ui_mass_edit/Autofill.svelte'
  import { massEditField } from '../ui_mass_edit/popup'
  import { cogMenu, fieldMenu, settingKeys, type FieldActions, type PanelSettings } from './menus'

  /** Every view of the Param Editor writes into this one. */
  const history: HistoryId = { editor: 'param', view: 0 }
  const modified = 'modified'

  const api = useProject()
  const view = useView()

  const mine = (event: Event) =>
    event.kind === 'view-changed' && event.project === api.id && event.editor === 'param' && event.view === view.view

  const answer = resource(() => api.call('param/fields/panel', { view: view.view }), {
    outdated: (event, value) =>
      mine(event) ||
      event.kind === 'settings-changed' ||
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' &&
        event.project === api.id &&
        (!value || event.docs.some((doc) => value.docs.includes(doc)))),
  })
  const panel = $derived(answer.value)
  const target = $derived(panel?.target)

  const stored = resource<PanelSettings>(() => callApp('settings/get', { keys: [...settingKeys] }), {
    outdated: (event) => event.kind === 'settings-changed',
  })
  const settings = $derived(stored.value ?? {})
  const set = (values: PanelSettings) => void callApp('settings/set', { values }).catch(report)

  /** The groups that the user closed, by param: they have the same names in many. */
  let closed = $state<Record<string, string[]>>({})

  let grid = $state<ReturnType<typeof PropertyGrid>>()
  let lastReveal: number | undefined
  $effect(() => {
    const jump = panel?.reveal
    const param = panel?.param
    if (!jump || !target || !param || lastReveal === jump.request) return
    const groups = closed[param] ?? []
    if (jump.group && groups.includes(jump.group)) {
      closed[param] = groups.filter((path) => path !== jump.group)
      return
    }
    if (grid?.reveal(jump.path, target)) lastReveal = jump.request
  })

  let field = $state<SearchField>()
  const isModified = $derived(panel?.search === modified)

  const search = $derived.by(() => {
    const param = panel?.doc
    const isStay = panel?.isStay
    const id = view.view
    return async (text: string) => {
      if (param == null) return
      if (isStay) await api.call('param/fields/search-stay', { view: id, param, text })
      else await api.call('param/view/search', { view: id, param, rows: null, fields: text })
    }
  })
  const toggleModified = () => void search(isModified ? '' : modified).catch(report)

  let counted = $state<string>()

  /** For the param that is shown when the menu opens. */
  const actions = (param: string): FieldActions => ({
    pin: (change) => void api.call('param/fields/pin', { param, change }).catch(report),
    reset: (path) => void api.call('param/fields/reset', { view: view.view, param, path }).catch(report),
    compare: (path) => void api.call('param/fields/compare', { view: view.view, param, path }).catch(report),
    searchRows: (text) => {
      if (panel?.doc != null)
        void api
          .call('param/view/search', { view: view.view, param: panel.doc, rows: text, fields: null })
          .catch(report)
    },
    count:
      settings.ParamEditor_Field_Context_Display_Field_Value_Distribution === false
        ? undefined
        : (name) => (counted = name),
    massEdit: (how, field) => massEditField(api, view.view, how, field),
    nameTarget: (path) => setNameTarget(api.id, path),
  })

  let clicked = $state.raw<{ row: number; path: string; onName: boolean }>()
  function menu(row: PropertyRow, onName: boolean, panel: FieldsPanel, param: string): MenuItem[] {
    const items = fieldMenu(row, panel, actions(param))
    const id = panel.target?.objects[0]
    if (panel.isStay || row.widget.kind === 'Group' || id === undefined) return items
    clicked = { row: id, path: row.path, onName }
    const details: MenuItem = row.path === 'ID' || row.path === 'Name' ? { heading: row.name } : { fields: information }
    return [
      {
        label: t('PARAM_FieldWindow_Context_Info_Header'),
        items: [
          details,
          {
            label: t('PARAM_FieldWindow_Context_Action_Copy_Field_Name'),
            onselect: () => void platform.writeClipboard(row.name).catch(report),
          },
        ],
      },
      ...items,
    ]
  }

  defineShortcuts([
    { id: 'ParamEditor_Focus_Searchbar', context: 'param/fields', run: () => (field ? field.focus() : false) },
  ])
</script>

{#snippet information()}
  {#if clicked}<FieldInformation {api} {...clicked} />{/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !target}
  <EmptyState title={t('PARAM_FieldWindow_SelectRow_Hint')} />
{:else if panel && target && panel.param !== null}
  {const param = $derived(panel.param)}
  {const error = $derived(
    panel.searchError === null ? undefined : `${t('PARAM_SE_Error_Search_Header')} ${panel.searchError}`,
  )}
  <div class={['fields', { compact: settings.ParamEditor_Enable_Compact_Mode }]}>
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('PARAM_FieldWindow_Options')}
        items={() => cogMenu(settings, panel.isStay, set, { modified: isModified, toggle: toggleModified })}
      />
      {#key panel.doc}
        <SearchField
          bind:this={field}
          value={panel.search}
          onfilter={search}
          {error}
          label={t('PARAM_FieldWindow_Search_Label')}
          placeholder={t('PARAM_FieldWindow_Search_Hint')}
          tip={error ?? t('PARAM_FieldWindow_Search_TT', keyText('ParamEditor_Focus_Searchbar'))}
        />
      {/key}
      {#if !panel.isStay}
        <Autofill {api} part="Fields" onfill={(text) => void search(text).catch(report)} />
        <IconButton
          icon="Filter"
          label={t('PARAM_FieldWindow_CogMenu_Filter_By_Modified')}
          tip={t('PARAM_FieldWindow_CogMenu_Filter_By_Modified_TT')}
          pressed={isModified}
          onclick={toggleModified}
        />
      {/if}
      {#if panel.search}
        <span class="count" role="status">{t('PARAM_FieldWindow_Search_Match_Count', panel.found, panel.total)}</span>
      {/if}
    </div>
    {#if panel.notice}
      <p class="notice"><Icon name="ExclamationTriangle" /> {panel.notice}</p>
    {/if}
    {#if !panel.isStay}
      <div class="maps">
        <RandomAppear view={view.view} />
        <Placement view={view.view} />
      </div>
    {/if}
    <div class="grid">
      <PropertyGrid
        bind:this={grid}
        {target}
        {history}
        label={t('PARAM_FieldWindow_Title')}
        helpOnIcon={settings.ParamEditor_Field_List_Tooltip_Mode === 0}
        highlightChanges={look.Interface_Vanilla_Highlight}
        background={settings.ParamEditor_Field_List_Display_Modified_Field_Bg}
        outdated={mine}
        frozen={!panel.isStay &&
        !settings.Param_PinGroups_ShowOnlyPinnedFields &&
        settings.ParamEditor_Field_List_Pinned_Stay_Visible
          ? (row) => row.widget.kind !== 'Group'
          : undefined}
        menu={(row, onName) => menu(row, onName, panel, param)}
        onnavigate={(command) => void navigate(command, api.id).catch(report)}
        bind:open={() => closed[param] ?? [], (paths) => (closed[param] = paths)}
      />
    </div>
    {#if !panel.isStay}<Graph view={view.view} />{/if}
  </div>
{/if}

{#if counted !== undefined}
  <Distribution view={view.view} field={counted} onclose={() => (counted = undefined)} />
{/if}

<style>
  .fields.compact {
    --kit-control: 1.3rem;
    --kit-gap: 0.15rem;
  }

  .fields {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .count {
    line-height: var(--kit-control);
    white-space: nowrap;
    color: var(--kit-muted);
  }

  .notice {
    margin: 0 0.3rem 0.3rem;
    color: var(--ImGui_Warning_Text_Color);
  }

  /* Over the fields, which keep half of the panel */
  .maps {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.5rem;
    max-height: 50%;
    padding: 0 0.5rem 0.4rem;
    overflow-y: auto;
  }

  .maps:not(:has(section)) {
    display: none;
  }

  .grid {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
</style>
