<!-- The params of the project. A click shows one in this view. -->
<script lang="ts">
  import { ApiError, platform, resource, useProject, type ListRow } from '$lib/api'
  import {
    Button,
    confirm,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    Menu,
    SearchField,
    t,
    tooltip,
    VirtualList,
  } from '$lib/kit'
  import { defineShortcuts, keyText, report, useView } from '$lib/shell'
  import { showReport } from '../data_transfer/actions'
  import { draftOf } from '../data_transfer/state.svelte'
  import Marked from '../finders_compare/Marked.svelte'
  import { paramMarks } from '../finders_compare/marks.svelte'
  import Autofill from '../ui_mass_edit/Autofill.svelte'
  import { paramCog, paramMenu, paramSettings, type Filter, type ParamActions } from './menus'
  import { listHeight, listOutdated, panelOutdated, pinnedShown, settingsOf } from './shared'

  const api = useProject()
  const view = useView()
  const settings = settingsOf(paramSettings)
  const rowHeight = $derived(listHeight(settings.values.ParamEditor_Enable_Compact_Mode))

  const answer = resource(() => api.call('param/params/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const panel = $derived(answer.value)
  const outdated = listOutdated(api.id, () => view.view)
  const marks = paramMarks()
  const names = draftOf(api.id).names

  async function answerNames(accept: boolean) {
    const prompt = panel?.namePrompt
    if (!prompt || names.answering) return
    names.answering = true
    try {
      const result = accept
        ? await api.startTask('param/names/import', {
            param: null,
            from: { kind: 'App', language: prompt.language },
          }).done
        : undefined
      await api.call('param/params/names-answered')
      answer.refresh()
      if (result && (result.notes.length || result.files.length)) await showReport(result)
    } catch (error) {
      report(error)
    } finally {
      names.answering = false
    }
  }

  /** The headings that the user closed. */
  let closed = $state<number[]>([])
  let field = $state<ReturnType<typeof SearchField>>()
  let list = $state<ReturnType<typeof VirtualList>>()

  const search = (text: string) => api.call('param/params/search', { view: view.view, text })
  const filter: Filter = {
    is: (text) => panel?.search === text,
    toggle: (text) => void search(panel?.search === text ? '' : text).catch(report),
  }

  const actions: ParamActions = {
    copy: (text) => void platform.writeClipboard(text).catch(report),
    pin: (param, pinned) => void api.call('param/params/pin', { param, pinned }).catch(report),
    export: (param) => void api.startTask('param/params/export', { param }).done.catch(report),
    reset: (param, name) => void reset(param, name).catch(report),
  }

  async function reset(param: number, name: string) {
    const counts = await api.call('param/reset-preview', { param })
    if (!counts) {
      const message = t('PARAM_Reset_Param_Already_Vanilla', name)
      report(new ApiError({ code: 'Refused', message, details: null }))
      return
    }
    const text = t('PARAM_Reset_Param_Dialog_Prompt', name, counts.changed, counts.removed, counts.restored)
    const title = t('SYS_Warning_Header')
    if (await confirm({ title, text, accept: t('PARAM_ParamWindow_Reset_Accept'), danger: true })) {
      await api.call('param/reset', { param })
    }
  }

  /** A second occurrence of a param in a category has its own list row and carries the original document ID. */
  const documentRow = (row: ListRow) => (row.cells[4] ? { ...row, id: Number(row.cells[4]) } : row)
  const menu = (row: ListRow | undefined) =>
    row && !row.heading && panel
      ? paramMenu(documentRow(row), panel.pins, panel.stayParams.includes(row.id), actions)
      : []
  const toggle = ({ id }: ListRow) =>
    (closed = closed.includes(id) ? closed.filter((other) => other !== id) : [...closed, id])

  const pinsApart = $derived(
    !settings.values.Param_PinGroups_ShowOnlyPinnedParams &&
      settings.values.ParamEditor_Param_List_Pinned_Stay_Visible !== false,
  )

  defineShortcuts([
    { id: 'ParamEditor_Focus_Searchbar', context: 'param/params', run: () => (field ? field.focus() : false) },
  ])
</script>

{#snippet param(row: ListRow)}
  {#if row.cells[3]}
    <span class="about" {@attach tooltip({ text: row.cells[3], wide: true })}><Icon name="QuestionCircle" /></span>
  {/if}
  <span class="kit-cut"><Marked {marks} row={documentRow(row)}>{row.cells[0]}</Marked></span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  {const error = $derived(
    panel.searchError === null ? undefined : `${t('PARAM_SE_Error_Search_Header')} ${panel.searchError}`,
  )}
  <div class="params">
    {#if panel.namePrompt && view.active}
      <div class="import" role="group" aria-label={t('PARAM_RowName_Dialog_Prompt', panel.namePrompt.label)}>
        <p>{t('PARAM_RowName_Dialog_Prompt', panel.namePrompt.label)}</p>
        <Button disabled={names.answering} onclick={() => void answerNames(true)}>
          {t('PARAM_RowNames_Import_Now')}
        </Button>
        <Button disabled={names.answering} onclick={() => void answerNames(false)}>{t('PARAM_RowNames_Skip')}</Button>
      </div>
    {/if}
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('PARAM_ParamWindow_Options')}
        items={() => paramCog(settings.values, panel, settings.set, filter)}
      />
      <div class="search">
        <SearchField
          bind:this={field}
          value={panel.search}
          onfilter={search}
          onleave={() => list?.focus()}
          {error}
          label={t('PARAM_ParamWindow_Search_Label')}
          placeholder={t('PARAM_ParamWindow_Search_Hint')}
          tip={error ?? t('PARAM_ParamWindow_Search_Hint_TT', keyText('ParamEditor_Focus_Searchbar'))}
        />
      </div>
      <Autofill {api} part="Params" onfill={(text) => void search(text).catch(report)} />
      <IconButton
        icon="Filter"
        label={t('PARAM_ParamWindow_CogMenu_Filter_Modified_Action')}
        tip={t('PARAM_ParamWindow_CogMenu_Filter_Modified_Action_TT')}
        pressed={filter.is('modified')}
        onclick={() => filter.toggle('modified')}
      />
      {#if panel.search}
        <span class="count" role="status">{t('PARAM_ParamWindow_Search_Match_Count', panel.found, panel.total)}</span>
      {/if}
    </div>
    {#if panel.gameVersion}
      <p class={['version', panel.isOld && 'old']}>
        {t(
          panel.isOld ? 'PARAM_ParamWindow_Title_Version_Out_of_Date' : 'PARAM_ParamWindow_Title_Version',
          panel.gameVersion,
        )}
      </p>
    {/if}
    {#if pinsApart && panel.pins.length}
      <div class="pins" style:height="calc({Math.min(panel.pins.length, pinnedShown) * rowHeight}rem + 2px)">
        <VirtualList
          source="param/params"
          args={{ view: view.view, pinned: true, pins: panel.pins }}
          label={t('PARAM_ParamWindow_Pinned')}
          row={param}
          multiple={false}
          {rowHeight}
          {outdated}
          {menu}
        />
      </div>
    {/if}
    <div class="list">
      <VirtualList
        bind:this={list}
        source="param/params"
        args={{
          view: view.view,
          search: panel.search,
          categories: panel.categoryRevision,
          closed,
          pins: pinsApart ? [] : panel.pins,
          round: panel.search ? marks.round : 0,
        }}
        label={t('PARAM_Window_Params')}
        row={param}
        multiple={false}
        active={panel.activeCopy ?? panel.active ?? undefined}
        {rowHeight}
        {outdated}
        ontoggle={toggle}
        {menu}
      >
        {#snippet empty()}<EmptyState title={t('PARAM_ParamWindow_No_Match')} />{/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<style>
  .params {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .import {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    padding: 0.4rem;
    border-bottom: 1px solid var(--kit-border);
  }

  .import p {
    flex: 1 1 10rem;
    margin: 0;
  }

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .count {
    line-height: var(--kit-control);
    white-space: nowrap;
    color: var(--kit-muted);
  }

  .version {
    margin: 0 0.4rem 0.3rem;
    color: var(--kit-muted);
  }

  .old {
    color: var(--ImGui_Warning_Text_Color);
  }

  .about {
    margin-right: 0.35rem;
    color: var(--kit-muted);
  }

  .pins,
  .list {
    display: flex;
    flex-direction: column;
  }

  .pins {
    flex: none;
    border-block: 1px solid var(--kit-line);
    margin-bottom: 0.3rem;
  }

  .list {
    flex: 1;
    min-height: 0;
  }
</style>
