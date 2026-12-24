<!-- The values of the field that this view shows, each with its ID and its time of day. They are edited in the list. -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Button,
    Dialog,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    NumberField,
    t,
    tooltip,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText } from '$lib/shell'
  import { targetMenu } from '../search_massedit/targets'
  import { transferMenu, transferShortcuts, useTransfer } from '../transfer/actions.svelte'
  import Buttons from '../transfer/Buttons.svelte'
  import Header from './Header.svelte'
  import { settingKeys, valueCog, valueMenu, valueMenubar, type ValueActions } from './menus'
  import { copyText, panelOutdated, run, settingsOf, useGparam } from './shared.svelte'
  import ValueCells from './ValueCells.svelte'

  const gparam = useGparam()
  const { api, view, answer } = gparam
  const panel = $derived(gparam.panel)
  const settings = settingsOf(settingKeys)
  const transfer = useTransfer(api, view, 'Values', () => panel)
  let list = $state<ReturnType<typeof VirtualList>>()

  const about = resource(() => api.call('gparam/field/info', { view: view.view }), {
    outdated: (event) => panelOutdated(api.id, () => view.view)(event, panel),
  })
  /** Not that of the field before, whose values can be of another kind. */
  const info = $derived(about.value && about.value.field === panel?.field?.id ? about.value : undefined)

  const hasTime = $derived(settings.values.GparamEditor_Value_List_Display_Time_Of_Day_Column !== false)
  const hasInfo = $derived(settings.values.GparamEditor_Value_List_Display_Information_Column ?? false)
  // Narrower than this the parts of a value can't be read, so the list scrolls sideways instead
  const least = $derived(info?.widget.kind === 'Color' || info?.widget.kind === 'Vector' ? '16rem' : '6rem')
  const hasSelected = $derived(!!panel?.rows.length)

  // The dialog of Duplicate. The offset is kept in the view, for the shortcut
  let duplicating = $state(false)
  let to = $state<{ id: string; time_of_day: string | null }>({ id: '0', time_of_day: null })
  let offset = $state('0')

  async function askDuplicate() {
    const field = await api.call('gparam/field/info', { view: view.view })
    if (!field?.duplicate) return
    to = { id: String(field.duplicate.id), time_of_day: field.duplicate.timeOfDay }
    offset = String(panel?.duplicateOffset ?? 0)
    duplicating = true
  }

  const by = $derived(/^\s*[+-]?\d+\s*$/.test(offset) ? Number(offset) : undefined)
  const setOffset = async () => {
    if (by !== undefined) await api.call('gparam/view/duplicate-offset', { view: view.view, offset: by })
  }

  const onSelected = (act: () => Promise<unknown>) => run(afterSelecting(act))
  const actions: ValueActions = {
    addFirst: () => run(api.call('gparam/values/add-first', { view: view.view })),
    duplicate: () => onSelected(() => api.call('gparam/values/duplicate', { view: view.view, to: null })),
    duplicateTo: () => onSelected(askDuplicate),
    remove: () => onSelected(() => api.call('gparam/values/delete', { view: view.view })),
    copyValue: () =>
      onSelected(async () => {
        const text = await api.call('gparam/value/text', { view: view.view })
        if (text !== null) copyText(text)
      }),
  }

  const context = 'gparam/values'
  const withField = (act: () => void) => () => (panel?.field && !isDialogOpen() ? act() : false)
  defineShortcuts([
    { id: 'Duplicate', context, run: withField(actions.duplicate) },
    { id: 'Delete', context, run: withField(actions.remove) },
    ...transferShortcuts(context, transfer),
  ])
  defineMenus({ editor: 'gparam', edit: () => [valueMenubar(hasSelected, actions)] })
</script>

{#snippet value(row: ListRow)}
  <ValueCells {api} {row} {info} {hasTime} hasTimes={panel?.hasTimeOfDay ?? false} history={view.history} />
{/snippet}

{#snippet header(key: string)}
  <span class="kit-cut" {@attach tooltip(t(`${key}_TT`) || undefined)}>{t(key)}</span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.field}
  <EmptyState title={t('GPARAM_Values_Choose_Field')} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('GPARAM_Editor_Value_List')}
      cog={() => valueCog(settings.values, settings.set, hasSelected, actions)}
      search={panel.searches.values}
      onsearch={(text, exact) => gparam.search('Values', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Clone"
        label={t('GPARAM_Values_Duplicate')}
        shortcut={keyText('Duplicate')}
        disabled={!hasSelected}
        onclick={actions.duplicate}
      />
      <IconButton
        icon="Trash"
        label={t('GPARAM_Values_Delete')}
        shortcut={keyText('Delete')}
        disabled={!hasSelected}
        onclick={actions.remove}
      />
      <Buttons kind="Values" act={transfer} />
    </Header>
    <div class="content">
      <div class="values" style:--least={least}>
        <div class={['header', hasTime && 'timed']}>
          {@render header('GPARAM_ValueList_Row_Header')}
          {@render header('GPARAM_ValueList_Row_ID_Header')}
          {#if hasTime}{@render header('GPARAM_ValueList_Row_Time_of_Day_Header')}{/if}
          {@render header('GPARAM_ValueList_Row_Value_Header')}
        </div>
        <div class="list">
          <VirtualList
            bind:this={list}
            source={context}
            args={{ view: view.view }}
            label={t('GPARAM_Editor_Value_List')}
            row={value}
            rowHeight={2}
            active={panel.active ?? undefined}
            outdated={gparam.outdated}
            menu={(row) => [
              ...valueMenu(row, actions),
              ...transferMenu('Values', !!row, transfer),
              ...targetMenu('Value', api.id, view.view, row, panel),
            ]}
          >
            {#snippet empty()}
              {#if panel.field?.count === 0}
                <EmptyState title={t('GPARAM_Values_None')}>
                  <Button onclick={actions.addFirst}>{t('GPARAM_Values_Add_First')}</Button>
                </EmptyState>
              {:else}
                <EmptyState title={t('GPARAM_List_No_Match')} />
              {/if}
            {/snippet}
          </VirtualList>
        </div>
      </div>
      {#if hasInfo && info}
        <aside aria-label={t('GPARAM_ValueList_Row_Information_Header')}>
          <h2>{t('GPARAM_ValueList_Row_Information_Header')}</h2>
          <p>{t('GPARAM_ValueList_InfoCol_Type', info.typeName)}</p>
          {#if info.description}<p>{info.description}</p>{/if}
          {#if info.options.length}
            <ul>
              {#each info.options as option (option.value)}
                <li>{option.value}{option.name && ` - ${option.name}`}</li>
              {/each}
            </ul>
          {/if}
        </aside>
      {/if}
    </div>
  </div>
{/if}

<Dialog
  bind:open={duplicating}
  title={t('GPARAM_ValueList_Context_Duplicate_Header')}
  apply={t('GPARAM_ValueList_Context_Duplicate_Header')}
  blocked={by === undefined ? t('PROPS_Invalid_Number', offset) : false}
  onapply={async () => {
    await setOffset()
    await api.call('gparam/values/duplicate', { view: view.view, to })
  }}
  oncancel={() => run(setOffset())}
>
  <label>
    <span>{t('GPARAM_ValueList_Context_DupeID')}</span>
    <NumberField value={to.id} oncommit={(text) => (to.id = text)} />
  </label>
  {#if to.time_of_day !== null}
    <label>
      <span>{t('GPARAM_ValueList_Context_DupeTime')}</span>
      <NumberField value={to.time_of_day} oncommit={(text) => (to.time_of_day = text)} />
    </label>
    <p class="hint">{t('GPARAM_ValueList_Context_DupeTime_TT')}</p>
  {/if}
  <label>
    <span>{t('GPARAM_ValueList_Context_DupeOffset')}</span>
    <NumberField value={offset} oncommit={(text) => (offset = text)} />
  </label>
  <p class="hint">{t('GPARAM_Values_Offset_Hint', keyText('Duplicate') ?? '')}</p>
</Dialog>

<style>
  .panel,
  .values,
  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .panel {
    height: 100%;
  }

  .content {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .values {
    --columns: 4rem 6rem minmax(var(--least), 1fr);
    flex: 3;
    overflow-x: auto;
  }

  .values:has(> .timed) {
    --columns: 4rem 6rem 6rem minmax(var(--least), 1fr);
  }

  .values > * {
    min-width: calc(12rem + var(--least));
  }

  .values:has(> .timed) > * {
    min-width: calc(18.5rem + var(--least));
  }

  .list {
    flex: 1;
  }

  .header {
    display: grid;
    grid-template-columns: var(--columns);
    gap: 0.4rem;
    padding: 0.2rem 0.6rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  aside {
    flex: 1;
    min-width: 8rem;
    padding: 0.3rem 0.6rem;
    overflow: auto;
    border-left: 1px solid var(--kit-line);
    white-space: pre-line;
  }

  h2 {
    margin: 0 0 0.4rem;
    font-size: inherit;
  }

  p {
    margin: 0.4rem 0;
  }

  ul {
    margin: 0;
    padding-left: 1rem;
  }

  label {
    display: grid;
    grid-template-columns: 6rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin-top: 0.4rem;
  }

  .hint {
    color: var(--kit-muted);
  }
</style>
