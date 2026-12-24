<!-- The event flags of the running game, on or off, the newest change first (`EventFlagTool.cs`). The game is read while this
     is shown. The history belongs to the project, so every editor shows the same. -->
<script lang="ts" module>
  /** A search for a flag in what an editor has. The first one also runs with a double click. */
  export interface FlagSearch {
    /** The key of its text. */
    label: string
    go: (flag: number) => void
  }

  /** Changing the loaded character is confirmed once, for every tool until the program ends. */
  let confirmed = false
</script>

<script lang="ts">
  import { platform, resource, useProject, type ListRow } from '$lib/api'
  import {
    Button,
    confirm,
    ErrorPanel,
    SearchField,
    Section,
    Select,
    t,
    tooltip,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { report } from '$lib/shell'
  import { ago, clock } from './time'
  import { useEventFlags } from './state.svelte'

  interface Props {
    searches?: FlagSearch[]
    /** What a click on a flag does: `search` runs the first search on a double click, `toggle` changes it in the game. */
    click?: 'search' | 'toggle'
  }

  let { searches = [], click = 'search' }: Props = $props()

  const api = useProject()
  const flags = useEventFlags()
  const game = $derived(flags.value)
  // An answer to every turn is a new object, and mostly the same version
  const version = $derived(game?.version)
  const watching = $derived(game?.since != null)

  const INTERVALS = [250, 500, 1000, 2000]
  const VIEWS = ['Changed', 'Log', 'On', 'Named', 'Range'] as const
  let view = $state<(typeof VIEWS)[number]>('Changed')
  let filter = $state('')
  const args = $derived({ view, filter })
  const found = resource(() => {
    void version
    return api.call('event-flags/found', args)
  })
  let list = $state<ReturnType<typeof VirtualList>>()
  $effect(() => {
    void version
    list?.refresh()
  })

  let now = $state(Date.now())
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(timer)
  })

  let typed = $state('')
  const id = $derived(/^\d{1,12}$/.test(typed.trim()) ? Number(typed) : 0)
  const wanted = resource(async () => {
    void version
    return id > 0 ? { id, ...(await api.call('event-flags/flag', { flag: id })) } : undefined
  })
  const shown = $derived(id > 0 && wanted.value?.id === id ? wanted.value : undefined)
  let writing = $state(false)
  const unwritable = $derived(
    writing || !watching || !shown || (shown.stored === false && t('EVENTFLAG_Write_Not_Stored', id)),
  )

  const stateText = (on: boolean) => t(on ? 'EVENTFLAG_Tool_On' : 'EVENTFLAG_Tool_Off')

  async function write(flag: number, on: boolean) {
    if (writing) return
    writing = true
    try {
      confirmed ||= await confirm({
        title: t('EVENTFLAG_Tool_Confirm_Title'),
        text: t('EVENTFLAG_Tool_Confirm_Text', flag, stateText(on)),
        accept: t('EVENTFLAG_Tool_Confirm_Change'),
        cancel: t('EVENTFLAG_Tool_Confirm_Cancel'),
      })
      if (confirmed) await flags.run(api.startTask('event-flags/write', { flag, on }).done)
    } finally {
      writing = false
    }
  }

  const options = (change: object) => {
    if (game) void flags.run(api.call('event-flags/options', { ...game.options, ...change }))
  }

  /** The cells of a row, as `rows.rs` makes them. */
  const cellsOf = ({ cells }: ListRow) => {
    const [at = '', flag = '', state = '', name = '', range = '', about = '', count = '', written = ''] = cells
    const on = state ? state === 'on' : undefined
    return { at: Number(at), flag, on, name, range, about, count: Number(count), written: !!written }
  }
  const isFlag = ({ cells }: ListRow) => cells.length > 2

  const when = ({ at, written }: ReturnType<typeof cellsOf>) => {
    if (!at) return ''
    return written ? t('EVENTFLAG_Tool_Written', ago(at, now)) : ago(at, now)
  }
  const changedAt = ({ at, count }: ReturnType<typeof cellsOf>) =>
    at
      ? t(count > 1 ? 'EVENTFLAG_Tool_Changed_TT_Count' : 'EVENTFLAG_Tool_Changed_TT', clock(at, true), count)
      : undefined

  /** The log has what a flag was then, and the switch is about now. */
  async function current(flag: number) {
    const { on } = await api.call('event-flags/flag', { flag })
    return on
  }

  async function toggle(event: MouseEvent, row: ListRow) {
    // One click, one change: not the second of a double click
    if (event.detail > 1) return
    const flag = Number(cellsOf(row).flag)
    const on = await current(flag)
    if (on !== null) await write(flag, !on)
  }

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row || !isFlag(row)) return []
    const cells = cellsOf(row)
    const flag = Number(cells.flag)
    const set = (on: boolean): MenuItem => ({
      label: t(on ? 'EVENTFLAG_Tool_Set_On' : 'EVENTFLAG_Tool_Set_Off'),
      disabled: !watching || writing || (view !== 'Log' && (cells.on === undefined || cells.on === on)),
      onselect: () => void write(flag, on).catch(report),
    })
    return [
      { label: t('EVENTFLAG_Tool_Copy_Id'), onselect: () => void platform.writeClipboard(cells.flag).catch(report) },
      ...searches.map(({ label, go }) => ({ label: t(label), onselect: () => go(flag) })),
      '-',
      set(true),
      set(false),
    ]
  }
</script>

{#snippet texts(row: ListRow)}
  {const cells = $derived(cellsOf(row))}
  <span {@attach tooltip(changedAt(cells))}>{when(cells)}</span>
  <span>{cells.flag}</span>
  <span class={{ on: cells.on, off: !cells.on }}>{cells.on === undefined ? '-' : stateText(cells.on)}</span>
  <span>{cells.name}</span>
  <span class="off" {@attach tooltip(cells.about ? { text: cells.about, wide: true } : undefined)}>{cells.range}</span>
{/snippet}

{#snippet flagRow(row: ListRow)}
  {#if !row.cells.length}
    <span class="cells"></span>
  {:else if !isFlag(row)}
    <span class="cells off">
      <span>{ago(Number(row.cells[0]), now)}</span>
      <span class="marker">{t(`EVENTFLAG_Tool_Marker_${row.cells[1]}`)}</span>
    </span>
  {:else if click === 'toggle'}
    <button type="button" class="cells" onclick={(event) => void toggle(event, row).catch(report)}>
      {@render texts(row)}
    </button>
  {:else}
    <span class="cells">{@render texts(row)}</span>
  {/if}
{/snippet}

<div class="tool">
  {#if flags.error}<ErrorPanel compact error={flags.error} />{/if}
  {#if game && !game.supported}
    <p>{t('EVENTFLAG_Tool_Not_Supported')}</p>
  {:else if game?.unavailable != null}
    <p>{game.unavailable}</p>
  {:else if game}
    <p class="off">{t(click === 'toggle' ? 'EVENTFLAG_Tool_Hint_Toggle' : 'EVENTFLAG_Tool_Hint')}</p>

    <Section title={t('EVENTFLAG_Tool_Game_Header')} tip={t('EVENTFLAG_Tool_Game_Header_TT')}>
      <p role="status" class={['kit-selectable', { bad: game.status === 'Failed' || game.status === 'NotFound' }]}>
        {game.options.paused ? t('EVENTFLAG_Tool_Paused') : game.message || t('GAMELINK_State_Waiting')}
      </p>
      {#if game.since !== null}<p>{t('EVENTFLAG_Tool_Watching_Since', clock(game.since))}</p>{/if}
      {#if game.stored}<p>{t('EVENTFLAG_Tool_Layout', game.stored)}</p>{/if}
      {#if game.skipped}<p class="warning">{t('EVENTFLAG_Tool_Skipped_Chunks', game.skipped)}</p>{/if}
      {#if game.unknown}<p class="bad">{t('EVENTFLAG_Tool_Unknown_Slots', game.unknown)}</p>{/if}
      <div class="line">
        <span>{t('EVENTFLAG_Tool_Interval')}</span>
        <Select
          label={t('EVENTFLAG_Tool_Interval')}
          tip={t('EVENTFLAG_Tool_Interval_TT')}
          value={String(game.options.interval)}
          options={INTERVALS.map((ms) => ({
            value: String(ms),
            label: t('EVENTFLAG_Tool_Interval_Value', ms / 1000),
          }))}
          onselect={(ms) => options({ interval: Number(ms) })}
        />
      </div>
      <div class="buttons">
        <Button
          tip={t(game.options.paused ? 'EVENTFLAG_Tool_Resume_TT' : 'EVENTFLAG_Tool_Pause_TT')}
          onclick={() => options({ paused: !game.options.paused })}
        >
          {t(game.options.paused ? 'EVENTFLAG_Tool_Resume' : 'EVENTFLAG_Tool_Pause')}
        </Button>
        <Button
          tip={t('EVENTFLAG_Tool_Reset_Baseline_TT')}
          onclick={() => flags.run(api.call('event-flags/reset-baseline'))}
        >
          {t('EVENTFLAG_Tool_Reset_Baseline')}
        </Button>
        <Button tip={t('EVENTFLAG_Tool_Clear_TT')} onclick={() => flags.run(api.call('event-flags/clear-history'))}>
          {t('EVENTFLAG_Tool_Clear')}
        </Button>
        <Button tip={t('EVENTFLAG_Tool_Detach_TT')} onclick={() => flags.run(api.startTask('event-flags/detach').done)}>
          {t('EVENTFLAG_Tool_Detach')}
        </Button>
      </div>
    </Section>

    <Section title={t('EVENTFLAG_Tool_Write_Header')} tip={t('EVENTFLAG_Tool_Write_Header_TT')}>
      <!-- Only the buttons apply it, so leaving the field does nothing -->
      <input
        class="kit-input"
        inputmode="numeric"
        maxlength={12}
        autocomplete="off"
        placeholder={t('EVENTFLAG_Tool_Write_Id_Hint')}
        aria-label={t('EVENTFLAG_Tool_Write_Id_Hint')}
        bind:value={typed}
        {@attach tooltip(t('EVENTFLAG_Tool_Write_Id_TT'))}
      />
      {#if shown?.stored === false}
        <p class="warning">{t('EVENTFLAG_Write_Not_Stored', id)}</p>
      {:else if shown}
        <p>{t('EVENTFLAG_Tool_Write_Current', shown.on === null ? '-' : stateText(shown.on))}</p>
      {/if}
      <div class="buttons">
        {#each [true, false] as on (on)}
          <Button
            disabled={unwritable}
            tip={t(on ? 'EVENTFLAG_Tool_Set_On_TT' : 'EVENTFLAG_Tool_Set_Off_TT')}
            onclick={() => write(id, on)}
          >
            {t(on ? 'EVENTFLAG_Tool_Set_On' : 'EVENTFLAG_Tool_Set_Off')}
          </Button>
        {/each}
      </div>
      {#if game.lastWrite}
        <p role="status" class={['kit-selectable', { bad: game.lastWrite.failed }]}>{game.lastWrite.message}</p>
      {/if}
    </Section>

    <Section title={t('EVENTFLAG_Tool_Flags_Header')} tip={t('EVENTFLAG_Tool_Flags_Header_TT')} fill>
      <div class="buttons" role="radiogroup" aria-label={t('EVENTFLAG_Tool_Flags_Header')}>
        {#each VIEWS as one (one)}
          <label {@attach tooltip(t(`EVENTFLAG_Tool_View_${one}_TT`))}>
            <input type="radio" value={one} bind:group={view} />
            {t(`EVENTFLAG_Tool_View_${one}`)}
          </label>
        {/each}
      </div>
      <SearchField
        value={filter}
        placeholder={t('EVENTFLAG_Tool_Filter_Hint')}
        tip={t('EVENTFLAG_Tool_Filter_TT')}
        onfilter={(text) => void (filter = text)}
      />
      {#if found.error}
        <ErrorPanel compact error={found.error} />
      {:else if found.value?.needsRange}
        <p>{t('EVENTFLAG_Tool_Range_Needed')}</p>
      {:else if view === 'On' && !watching}
        <p>{t('EVENTFLAG_Tool_Not_Watching')}</p>
      {:else if view === 'Changed' && found.value?.count === 0 && !filter.trim()}
        <p>
          {game.since === null
            ? t('EVENTFLAG_Tool_Not_Watching')
            : t('EVENTFLAG_Tool_Changed_Empty', clock(game.since))}
        </p>
      {:else if found.value}
        <p>{t(found.value.truncated ? 'EVENTFLAG_Tool_Count_Truncated' : 'EVENTFLAG_Tool_Count', found.value.count)}</p>
        <div class="table">
          <div class="cells head" aria-hidden="true">
            {#each ['Changed', 'Flag', 'State', 'Name', 'Range'] as column (column)}
              <span>{t(`EVENTFLAG_Tool_Column_${column}`)}</span>
            {/each}
          </div>
          <VirtualList
            bind:this={list}
            source="event-flags/flags"
            {args}
            label={t('EVENTFLAG_Tool_Flags_Header')}
            row={flagRow}
            selectable={false}
            {menu}
            onactivate={click === 'search' && searches.length
              ? (row) => isFlag(row) && searches[0]!.go(Number(cellsOf(row).flag))
              : undefined}
          />
        </div>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    min-height: 100%;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .line,
  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .table {
    display: flex;
    flex: 1 0 18rem;
    flex-direction: column;
    border: 1px solid var(--kit-line);
  }

  .cells {
    display: grid;
    flex: 1;
    grid-template-columns: 6.5rem 6.5rem 3rem minmax(4rem, 1fr) minmax(4rem, 1fr);
    gap: 0.5rem;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .cells > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .head {
    flex: none;
    padding: 0.15rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
    font-weight: 600;
  }

  .cells > .marker {
    grid-column: 2 / -1;
  }

  .on {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .off {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .bad {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
