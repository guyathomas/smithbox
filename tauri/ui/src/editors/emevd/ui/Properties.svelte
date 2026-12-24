<!-- What is known of the active line, and its arguments; or the event, when its header is selected (`EmevdProperties.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    EmptyState,
    ErrorPanel,
    Menu,
    SearchField,
    Select,
    t,
    Table,
    TextField,
    tooltip,
    type TableColumn,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { EmevdEventProperties, EmevdLineProperties } from '../../../bindings/ed-emevd/ui'
  import ArgFields from './ArgFields.svelte'
  import { isFound, restName, RESTS } from './format'
  import { settingKeys, typeColumn } from './menus'
  import Part from './Part.svelte'
  import { panelOutdated, run, useCatalog, useEmevd } from './shared.svelte'
  import { newBytes, setValue } from './values'

  const emevd = useEmevd()
  const { api, view } = emevd
  const panel = $derived(emevd.panel)
  const settings = settingsOf(settingKeys)
  const catalog = useCatalog(api)
  const outdated = panelOutdated(api.id, () => view.view)

  type Shown = { kind: 'line'; line: EmevdLineProperties } | { kind: 'event'; event: EmevdEventProperties } | undefined
  const active = $derived(panel?.active ?? null)
  const event = $derived(panel?.event ?? null)
  const answer = resource<Shown>(
    async () => {
      if (active !== null) return { kind: 'line', line: await api.call('emevd/line', { line: active }) }
      if (event !== null) return { kind: 'event', event: await api.call('emevd/event/details', { event }) }
      return undefined
    },
    { outdated },
  )
  const shown = $derived(event === null ? undefined : answer.value)

  /** It stays while the selection changes. */
  let search = $state('')

  type Row = [name: string, value: string, tip?: string]
  const lineRows = ({ index, key, layout, layer }: EmevdLineProperties): Row[] => [
    ['Line', String(index)],
    ['Key', key],
    ...(layout
      ? ([
          ['Name', layout.name ?? t('EMEVD_Properties_Unnamed')],
          ['Japanese_Name', layout.japaneseName ?? ''],
          ['Class', layout.class ?? ''],
          [
            'Confidence',
            layout.confidence ?? '',
            layout.confidence ? t(`EMEVD_Confidence_${layout.confidence}_TT`) : undefined,
          ],
          ['Source', layout.source ?? ''],
          ['Exe', layout.exe ?? ''],
          ['Name_Source', layout.nameSource ?? ''],
          ['Uses', String(layout.uses)],
        ] satisfies Row[])
      : ([['Name', t('EMEVD_Properties_No_Layout')]] satisfies Row[])),
    ['Layer', layer === null ? '' : `0x${layer.toString(16).toUpperCase().padStart(8, '0')}`],
  ]
  const asByte = (offset: number) => `+${offset.toString(16).toUpperCase().padStart(2, '0')}`

  const hasTypes = $derived(settings.values.EmevdEditor_Properties_Display_Type_Column ?? false)
  const argColumns = $derived<TableColumn[]>([
    { id: 'arg', label: t('EMEVD_Properties_Col_Arg'), share: 0.4 },
    ...(hasTypes ? [{ id: 'type', label: t('EMEVD_Properties_Col_Type'), share: 0.12 }] : []),
    { id: 'value', label: t('EMEVD_Properties_Col_Value'), share: 0.6 },
  ])
  const parameterColumns: TableColumn[] = (['Slot', 'Line', 'Target', 'Arg'] as const).map((id) => ({
    id,
    label: t(`EMEVD_Properties_Col_${id}`),
    share: id === 'Line' ? 2 : 1,
  }))
</script>

{#snippet row(name: string, value: string, tip?: string)}
  {const label = $derived(t(`EMEVD_Properties_${name}`))}
  {#if value && isFound(search, label, value)}
    <dt>{label}</dt>
    <dd {@attach tooltip(tip)}>{value}</dd>
  {/if}
{/snippet}

{#snippet ofLine(line: EmevdLineProperties)}
  {const args = $derived(line.args.filter(({ name, japaneseName, type }) => isFound(search, name, japaneseName, type)))}
  {#if panel && panel.lines.length > 1}
    <p class="many" {@attach tooltip(t('EMEVD_Properties_Many_TT'))}>
      {t('EMEVD_Properties_Many', panel.lines.length)}
    </p>
  {/if}
  {#if line.problem !== null}<p class="warning">{line.problem}</p>{/if}
  {#if line.starts?.event != null}
    <div class="call">
      <Button
        icon="LongArrowRight"
        onclick={() => run(api.call('emevd/view/follow', { view: view.view, line: line.line }))}
      >
        {t('EMEVD_Properties_Call_Go', line.starts.file ?? panel?.file?.name ?? '', line.starts.label)}
      </Button>
    </div>
  {:else if line.starts}
    <p class="warning">{t('EMEVD_Properties_Call_Missing', line.starts.label)}</p>
  {/if}
  <Part part="details" title={t('EMEVD_Properties_Section_Details')} tip={t('EMEVD_Properties_Section_Details_TT')}>
    <dl>
      {#each lineRows(line) as [name, value, tip] (name)}{@render row(name, value, tip)}{/each}
    </dl>
    {#if line.layout?.warnings}<p class="warning">{line.layout.warnings}</p>{/if}
  </Part>
  {#if line.args.length}
    <Part
      part="arguments"
      title={t('EMEVD_Properties_Section_Args')}
      tip={t('EMEVD_Properties_Section_Args_TT')}
      count={line.args.length}
    >
      {#if line.kind === 'Skip' || line.kind === 'Goto'}
        <p class="warning">{t('EMEVD_Edit_Flow_Arg_Warning')}</p>
      {/if}
      <Table columns={argColumns} label={t('EMEVD_Properties_Section_Args')}>
        {#each args as arg (arg.offset)}
          <div class="kit-table-row">
            <span
              {@attach tooltip(
                [
                  asByte(arg.offset),
                  arg.japaneseName,
                  arg.optional && t('EMEVD_Properties_Arg_Optional_TT'),
                  arg.inferred && t('EMEVD_Properties_Arg_Inferred_TT'),
                ]
                  .filter(Boolean)
                  .join('\n'),
              )}
            >
              {arg.name}
            </span>
            {#if hasTypes}<span class="muted">{arg.type}</span>{/if}
            <ArgFields {api} view={view.view} {line} {arg} catalog={catalog.value} />
          </div>
        {/each}
      </Table>
    </Part>
  {/if}
  <Part part="raw" title={t('EMEVD_Properties_Raw')} tip={t('EMEVD_Properties_Section_Raw_TT')}>
    {#if line.problem === null && line.layout}
      <p class="bytes">{line.raw}</p>
    {:else if line.raw}
      <div {@attach tooltip(t('EMEVD_Edit_Raw_TT'))}>
        <TextField
          value={line.raw}
          target={{ line: line.line, raw: line.raw }}
          label={t('EMEVD_Properties_Raw')}
          oncommit={async (text, { line, raw }) => {
            await setValue(api, view.view, line, 0, newBytes(raw, text))
          }}
        />
      </div>
    {/if}
  </Part>
{/snippet}

{#snippet ofEvent(of: EmevdEventProperties)}
  <Part part="details" title={t('EMEVD_Properties_Section_Details')} tip={t('EMEVD_Properties_Section_Event_TT')}>
    <dl>
      {@render row('Event_ID', String(of.id))}
      {@render row('Event_Name', of.name || '-')}
      {#if isFound(search, t('EMEVD_Properties_Event_Rest'), restName(of.rest))}
        <dt>{t('EMEVD_Properties_Event_Rest')}</dt>
        <dd>
          <Select
            value={of.rest}
            options={RESTS.map((value) => ({ value, label: restName(value) }))}
            target={of.event}
            onselect={(rest, event) =>
              api.call('emevd/event/set-rest', { view: view.view, events: [event], rest: rest as typeof of.rest })}
            label={t('EMEVD_Properties_Event_Rest')}
            tip={t('EMEVD_Edit_Rest_TT')}
          />
        </dd>
      {/if}
      {@render row('Event_Instructions', String(of.lineCount))}
      {@render row('Event_Parameters', String(of.parameters.length))}
    </dl>
  </Part>
  {#if of.parameters.length}
    <Part
      part="parameters"
      title={t('EMEVD_Properties_Parameter_Table')}
      tip={t('EMEVD_Properties_Parameter_Table_TT')}
      count={of.parameters.length}
    >
      <Table columns={parameterColumns} label={t('EMEVD_Properties_Parameter_Table')}>
        {#each of.parameters as { slot, index, line, lineName, target, arg }, at (at)}
          {#if isFound(search, arg, lineName, slot)}
            <div class="kit-table-row">
              <span class="slot">{slot}</span>
              {#if line !== null}
                <button
                  class="kit-cut"
                  onclick={() => run(api.call('emevd/view/select-line', { view: view.view, line, how: 'One' }))}
                >
                  {index}
                  {lineName}
                </button>
              {:else}
                <span class="warning">{index}</span>
              {/if}
              <span>{asByte(target)}</span>
              <span class={[arg === null && 'warning']}>{arg ?? t('EMEVD_Properties_Param_No_Arg')}</span>
            </div>
          {/if}
        {/each}
      </Table>
    </Part>
  {/if}
{/snippet}

{#if (emevd.answer.error && !panel) || (answer.error && !shown && event !== null)}
  <ErrorPanel error={emevd.answer.error ?? answer.error} onretry={() => (emevd.answer.refresh(), answer.refresh())} />
{:else if panel}
  <div class="panel">
    <div class="bar">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => typeColumn(settings)} />
      <div class="search">
        <SearchField
          value={search}
          onfilter={(text) => (search = text)}
          label={t('EMEVD_Properties_Header')}
          placeholder={t('EMEVD_Properties_Search_Hint')}
          tip={t('EMEVD_Properties_Search_TT')}
        />
      </div>
    </div>
    <div class="content">
      {#if !shown}
        {#if event === null}<EmptyState title={t('EMEVD_Properties_Nothing')} />{/if}
      {:else if shown.kind === 'line'}
        {@render ofLine(shown.line)}
      {:else}
        {@render ofEvent(shown.event)}
      {/if}
    </div>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .bar {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  .content {
    flex: 1;
    min-height: 0;
    padding: 0 0.3rem;
    overflow: auto;
  }

  p {
    margin: 0.3rem;
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0.2rem 0.8rem;
    margin: 0.3rem;
  }

  dt,
  .muted {
    color: var(--kit-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .call {
    padding: 0.2rem 0 0.4rem;
  }

  .many {
    color: var(--ImGui_AliasName_Text);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .bytes {
    font-family: monospace;
    user-select: text;
  }

  .slot {
    color: #f2bf40;
  }

  button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
