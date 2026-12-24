<!-- The event that this view shows, as blocks (`EmevdBlockView.cs`): its header, a block for each instruction, the brackets of
     the jumps that no block shows, and the comments beside them. Only the rows in sight are there. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { resource } from '$lib/api'
  import {
    Button,
    ContextMenu,
    drag,
    drop,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    Menu,
    SearchField,
    t,
    TextArea,
    tooltip,
    type Anchor,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, settingsOf } from '$lib/shell'
  import type { EmevdLinePlace } from '../../../bindings/ed-emevd/emevd_core'
  import type { EmevdViewLine, SelectEmevdBy } from '../../../bindings/ed-emevd/ui'
  import { followSearches } from '../tools/asked.svelte'
  import Block from './Block.svelte'
  import { blockColor, GAP, HAT, headOf, isLine, nextMatch, restName, rowAt, rowsOfLines, step, topsOf } from './format'
  import { blockItems, scriptCog, settingKeys, viewItems, type BlockActions, type ScriptActions } from './menus'
  import { panelOutdated, run, scriptOutdated, useCatalog, useEmevd } from './shared.svelte'
  import ValuePopup from './ValuePopup.svelte'

  const emevd = useEmevd()
  followSearches(emevd)
  const { api, view } = emevd
  const of = $derived({ view: view.view })
  const panel = $derived(emevd.panel)
  const settings = settingsOf(settingKeys)
  const catalog = useCatalog(api)
  const nested = $derived(settings.values.EmevdEditor_Structured_View ?? true)
  const inline = $derived(settings.values.EmevdEditor_Inline_MustSub_Calls ?? false)
  const answer = resource(() => api.call('emevd/view/script', { ...of, nested, inline }), {
    outdated: scriptOutdated(api.id, () => view.view),
  })
  const canWrap = resource(() => api.call('emevd/selection/can-wrap', of), {
    outdated: panelOutdated(api.id, () => view.view),
  })

  const script = $derived(answer.value)
  // Between two answers the panel can be ahead of the blocks
  const lines = $derived(script && panel?.event === script.event ? panel.lines : [])
  const selected = $derived(new Set(lines))
  const active = $derived(lines.length ? (panel?.active ?? null) : null)
  const at = $derived(script?.lines.findIndex(({ line }) => line === active) ?? -1)

  /* Where everything is, in rem */

  const LANE = 0.5
  const tops = $derived(topsOf(script?.rows ?? []))
  const rowOf = $derived(script ? rowsOfLines(script) : [])
  const lanes = $derived(Math.min(script?.laneCount ?? 0, 12))
  const numbers = $derived(String(script?.lines.length ?? 0).length * 0.6 + 0.5)
  const margin = $derived(numbers + lanes * LANE + 0.4)
  const hasComments = $derived(
    !!settings.values.EmevdEditor_Show_Comments &&
      !!script &&
      (script.comment !== null || script.rows.some((row) => isLine(row) && script.lines[row.line]!.comment !== null)),
  )
  const COMMENTS = 17

  let box = $state<HTMLElement>()
  let sheet = $state<HTMLElement>()
  let scrolled = $state(0)
  let height = $state(0)
  const rem = $derived.by(() => {
    void height
    return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16
  })
  const first = $derived(rowAt(tops, scrolled / rem - HAT))
  const last = $derived(rowAt(tops, (scrolled + height) / rem - HAT))
  const shown = $derived(
    script ? script.rows.slice(first, last + 1).map((row, index) => ({ row, index: first + index })) : [],
  )
  /** The blocks that reach into what is in sight: their left side goes from the head to the foot. */
  const arms = $derived(
    (script?.rows ?? [])
      .map((row, index) => ({ row, index }))
      .filter(({ row, index }) => row.kind === 'Line' && row.endRow !== null && row.endRow >= first && index <= last),
  )
  const brackets = $derived(
    (script?.brackets ?? [])
      .map((span) => ({ ...span, top: rowOf[span.from]!, bottom: rowOf[span.to]! }))
      .filter(({ top, bottom }) => bottom >= first && top <= last),
  )
  const indent = (index: number) => {
    const row = script!.rows[index]!
    return margin + row.depth * 1.2 + (row.conditionOf === null ? 0 : 0.7)
  }

  /** As little as it takes, or to the upper third when it is far away. */
  function showRow(index: number) {
    if (!box) return
    const top = (HAT + tops[index]!) * rem
    const bottom = (HAT + tops[index + 1]!) * rem
    const { scrollTop, clientHeight } = box
    if (bottom < scrollTop || top > scrollTop + clientHeight) box.scrollTop = Math.max(0, top - clientHeight / 3)
    else if (top < scrollTop) box.scrollTop = index ? top : 0
    else if (bottom > scrollTop + clientHeight) box.scrollTop = bottom - clientHeight
  }
  // What was shown last, so that an edit elsewhere doesn't scroll back to the selection
  let before: { event?: number; active?: number | null } = {}
  $effect(() => {
    if (!script || !box || !height || panel?.event !== script.event) return
    const now = { event: script.event, active }
    const isOther = now.event !== before.event
    if (!isOther && now.active === before.active) return
    // The blocks may not have the new line yet
    if (active !== null && at < 0) return
    before = now
    if (at >= 0) void tick().then(() => showRow(rowOf[at]!))
    else box.scrollTop = 0
  })

  /* What is done to the blocks */

  const select = (line: number | null, how: SelectEmevdBy = 'One') =>
    run(api.call('emevd/view/select-line', { ...of, line, how }))
  const uid = (index: number) => script!.lines[index]!.line
  const collapse = (line: number | null, collapsed: boolean) =>
    run(api.call('emevd/view/collapse', { ...of, line, collapsed }))

  async function goTo() {
    // With what was typed last
    const now = await api.call('emevd/view/script', { ...of, nested, inline })
    const found = now?.matches && nextMatch(now.matches, at < 0 ? null : at)
    if (now && found != null) {
      await api.call('emevd/view/select-line', { ...of, line: now.lines[found]!.line, how: 'One' })
    }
  }
  const acts = $derived<ScriptActions>({
    back: panel?.canGoBack ? () => run(api.call('emevd/view/back', of)) : undefined,
    goTo: script?.matches ? () => run(goTo()) : undefined,
    collapse: script && nested ? (all) => collapse(null, all) : undefined,
  })
  const blocks: BlockActions = {
    step: (down) => run(api.call('emevd/selection/step', { ...of, down })),
    copy: () => run(api.call('emevd/selection/copy', of)),
    cut: () => run(api.call('emevd/selection/cut', of)),
    paste: () => run(api.call('emevd/selection/paste', of)),
    duplicate: () => run(api.call('emevd/selection/duplicate', of)),
    remove: () => run(api.call('emevd/selection/delete', of)),
    wrap: (instruction) => run(api.call('emevd/selection/wrap', { ...of, ...instruction })),
  }
  const can = $derived({
    lines: lines.length > 0,
    paste: !!script && !!panel?.copied,
    wrap: canWrap.value ?? false,
  })
  const hasMustSub = $derived(['DS2', 'DS2S'].includes(catalog.value?.game ?? ''))
  defineMenus({
    editor: 'emevd',
    edit: () => blockItems(can, catalog.value, blocks),
    view: () => viewItems(settings, hasMustSub, acts),
  })

  const context = 'emevd/script'
  const onLines = (act: () => void) => () => (can.lines && !isDialogOpen() ? act() : false)
  defineShortcuts([
    { id: 'Delete', context, run: onLines(blocks.remove) },
    { id: 'Duplicate', context, run: onLines(blocks.duplicate) },
    { id: 'Copy', context, run: onLines(blocks.copy) },
    { id: 'Paste', context, run: () => (can.paste && !isDialogOpen() ? blocks.paste() : false) },
    { id: 'Reorder_Up', context, repeat: true, run: onLines(() => blocks.step(false)) },
    { id: 'Reorder_Down', context, repeat: true, run: onLines(() => blocks.step(true)) },
  ])

  /* Comments. The item is the event or a line */

  interface Writing {
    item: number
    /** Undefined for the header. */
    line?: number
    text: string
  }
  let writing = $state.raw<Writing>()
  let area = $state<ReturnType<typeof TextArea>>()
  // The block may be gone, or another event shown. What was typed is kept then: the field applies when it goes away
  $effect(() => {
    const item = writing?.item
    if (item === undefined || !script) return
    if (item !== script.event && !script.lines.some(({ line }) => line === item)) writing = undefined
  })

  async function write(line: EmevdViewLine | undefined) {
    if (!script) return
    writing = { item: line?.line ?? script.event, line: line?.line, text: (line ?? script).comment ?? '' }
    if (!settings.values.EmevdEditor_Show_Comments) settings.set({ EmevdEditor_Show_Comments: true })
    await tick()
    area?.focus()
  }
  const setComment = (text: string, item: number) => api.startTask('emevd/comment/set', { item, text }).done
  const commentItems = (line: EmevdViewLine | undefined): MenuItem[] => {
    const of = line ?? script
    if (!of) return []
    const item = line?.line ?? script!.event
    const has = of.comment !== null
    return [
      {
        label: t(has ? 'EMEVD_Comment_Edit' : 'EMEVD_Comment_Add'),
        tip: t('EMEVD_Comment_Add_TT'),
        onselect: () => void write(line),
      },
      ...(has ? [{ label: t('EMEVD_Comment_Remove'), onselect: () => run(setComment('', item)) }] : []),
    ]
  }
  const firstLine = (text: string) => {
    const [line = '', ...more] = text.split(/\r?\n/)
    return more.join('').trim() ? `${line}…` : line
  }

  /* The mouse and the keys */

  interface Hit {
    /** Undefined for the header. */
    line?: EmevdViewLine
    index: number
    element: Element
  }
  function hit(target: EventTarget | null): Hit | undefined {
    const element = (target as Element).closest('[data-index]')
    if (!element || !script) return undefined
    const index = Number((element as HTMLElement).dataset.index)
    if (index < 0) return { index, element }
    const row = script.rows[index]
    return row && isLine(row) ? { line: script.lines[row.line], index, element } : undefined
  }

  let changing = $state.raw<{ line: number; offset: number; sets?: string; anchor: Anchor }>()
  /** Pressed on one of several selected lines: a drag takes them all, and a click leaves only this one. */
  let pending: number | undefined
  /** The value that the button went down on. */
  let pressed: HTMLElement | undefined

  function press(event: PointerEvent) {
    pending = pressed = undefined
    const at = hit(event.target)
    if (!at || event.button === 1) return
    const target = event.target as HTMLElement
    if (at.line === undefined) return select(null)
    const { line } = at.line
    if (event.button === 2) {
      if (!selected.has(line)) select(line)
      return
    }
    if (target.closest('[data-toggle]')) return collapse(line, script!.rows[at.index]!.hidden === null)
    if (event.ctrlKey || event.metaKey) return select(line, 'Toggle')
    if (event.shiftKey) return select(line, 'Range')
    if (selected.size > 1 && selected.has(line)) {
      pending = line
      return
    }
    select(line)
    pressed = target.closest<HTMLElement>('[data-offset]') ?? undefined
  }

  function click(event: MouseEvent) {
    if (pending !== undefined) select(pending)
    pending = undefined
    const chip = (event.target as HTMLElement).closest<HTMLElement>('[data-offset]')
    const line = hit(event.target)?.line
    if (!chip || chip !== pressed || !line) return
    changing = {
      line: line.line,
      offset: Number(chip.dataset.offset),
      sets: chip.dataset.sets,
      anchor: chip.getBoundingClientRect(),
    }
  }

  function doubleClick(event: MouseEvent) {
    const line = hit(event.target)?.line
    if (!line || (event.target as Element).closest('[data-toggle]')) return
    changing = undefined
    follow(line)
  }
  const follow = (line: EmevdViewLine | undefined) => {
    if (line?.starts) run(api.call('emevd/view/follow', { ...of, line: line.line }))
  }

  function menu(event: MouseEvent): MenuItem[] {
    if (!script) return []
    const comment = (event.target as HTMLElement).closest<HTMLElement>('[data-comment]')
    // By a key the menu is of the selected block
    const at = event.target === box ? undefined : hit(event.target)
    const of = comment ? Number(comment.dataset.comment) : at ? at.line?.line : (active ?? undefined)
    const line = script.lines.find(({ line }) => line === of)
    if (comment) return commentItems(line).toReversed()
    if (event.button === 2 && !at) return []
    if (!line) return commentItems(undefined)
    // The panel follows the click only later. One line can always be wrapped
    const isNew = !selected.has(line.line)
    return [
      ...blockItems({ ...can, lines: true, wrap: isNew || can.wrap }, catalog.value, blocks),
      '-',
      ...commentItems(line),
    ]
  }

  function go(line: number | null | undefined, extend: boolean) {
    if (line === undefined || !script) return
    select(line === null ? null : uid(line), extend && line !== null ? 'Range' : 'One')
  }

  function key(event: KeyboardEvent) {
    if (!script || event.target !== box || event.altKey) return
    const { key, shiftKey } = event
    if (event.ctrlKey || event.metaKey) {
      if (key.toLowerCase() !== 'a') return
      event.preventDefault()
      return run(api.call('emevd/view/select-lines', { ...of, lines: script.lines.map(({ line }) => line) }))
    }
    const from = at < 0 ? null : at
    const row = from === null ? undefined : script.rows[rowOf[from]!]
    const isHead = !!row && row.line === from && (row.endRow !== null || row.hidden !== null)
    if (key === 'ArrowDown' || key === 'ArrowUp') go(step(script, from, key === 'ArrowDown'), shiftKey)
    else if (key === 'ArrowLeft' && nested && from !== null) {
      if (isHead && row.hidden === null) collapse(uid(from), true)
      else go(headOf(script, from), shiftKey)
    } else if (key === 'ArrowRight' && nested && isHead) collapse(uid(from!), false)
    else if (key === 'Enter' && from !== null) follow(script.lines[from])
    else if (key === 'Backspace') acts.back?.()
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  /* Dragging blocks to another place */

  interface Dragged {
    view: number
    lines: number[]
  }
  let place = $state<number>()
  /** An instruction of the palette. */
  const isInstruction = (data: unknown): data is { instruction: { bank: number; id: number } } =>
    typeof data === 'object' && data !== null && 'instruction' in data
  const isDragged = (data: unknown): data is Dragged =>
    typeof data === 'object' && data !== null && 'view' in data && data.view === view.view && 'lines' in data
  /** The row under the pointer, or -1 for the header. */
  function placeAt(y: number) {
    const top = (y - sheet!.getBoundingClientRect().top) / rem - HAT
    if (top < 0) return -1
    return top <= tops.at(-1)! ? rowAt(tops, top) : undefined
  }
  const target = (index: number): EmevdLinePlace => {
    if (index < 0) return 'Top'
    const { kind, line } = script!.rows[index]!
    return { Row: { kind, line: uid(line) } }
  }
</script>

{#snippet bubble(item: number, line: EmevdViewLine | undefined, text: string | null, top: number, high: number)}
  {#if writing?.item === item}
    <div
      class="writing"
      style:top="{top}rem"
      style:width="{COMMENTS}rem"
      onfocusout={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) writing = undefined
      }}
    >
      <TextArea
        bind:this={area}
        value={writing.text}
        target={item}
        rows={5}
        label={t('EMEVD_Comment_Edit')}
        oncommit={(text, item) => run(setComment(text, item))}
      />
      <span>{t('EMEVD_Comment_Hint')}</span>
    </div>
  {:else if text !== null && hasComments}
    <button
      class={['bubble', { selected: line ? selected.has(line.line) : !lines.length }]}
      style:top="{top}rem"
      style:height="{high}rem"
      style:width="{COMMENTS}rem"
      data-comment={item}
      onclick={() => (select(line?.line ?? null), void write(line))}
      {@attach tooltip({ text: t('EMEVD_Comment_Bubble_TT', text), wide: true })}
    >
      {firstLine(text)}
    </button>
  {/if}
{/snippet}

{#if (emevd.answer.error && !panel) || (answer.error && !script)}
  <ErrorPanel error={emevd.answer.error ?? answer.error} onretry={() => (emevd.answer.refresh(), answer.refresh())} />
{:else if panel}
  <div class="panel">
    <div class="bar">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => scriptCog(settings, hasMustSub, acts)} />
      <div class="search">
        <SearchField
          value={panel.scriptSearch.text}
          exact={panel.scriptSearch.exact}
          onfilter={(text, exact) => emevd.search('Script', text, exact)}
          onleave={() => run(goTo())}
          label={t('EMEVD_Script_Header')}
          placeholder={t('EMEVD_Filter_Hint')}
          tip={t('EMEVD_Filter_TT', '+', '|')}
        />
      </div>
      <Button disabled={!acts.goTo} onclick={() => acts.goTo?.()} tip={t('EMEVD_Filter_Go_To_TT')}>
        {t('EMEVD_Filter_Go_To')}
      </Button>
      {#if script?.matches}
        <span class={['count', !script.matches.length && 'warning']} role="status">
          {t('EMEVD_Filter_Matches', script.matches.length)}
        </span>
      {/if}
      <IconButton
        icon="ArrowLeft"
        label={t('EMEVD_Script_Back')}
        tip={t('EMEVD_Script_Back_TT')}
        disabled={!acts.back}
        onclick={() => acts.back?.()}
      />
      <IconButton
        icon="Compress"
        label={t('EMEVD_View_Collapse_All')}
        tip={t('EMEVD_View_Collapse_All_TT')}
        disabled={!acts.collapse}
        onclick={() => acts.collapse?.(true)}
      />
      <IconButton
        icon="Expand"
        label={t('EMEVD_View_Expand_All')}
        tip={t('EMEVD_View_Expand_All_TT')}
        disabled={!acts.collapse}
        onclick={() => acts.collapse?.(false)}
      />
    </div>
    {#if !script}
      <EmptyState title={t('EMEVD_Script_No_Event')} />
    {:else}
      <div class="summary">
        <span>{t('EMEVD_Script_Summary', script.lines.length, script.slots.length)}</span>
        {#each [['Undecoded', script.undecodedLines], ['Bad_Params', script.badParams], ['Broken_Spans', script.brokenJumps]] as const as [name, count] (name)}
          {#if count}
            <span class="warning" {@attach tooltip(t(`EMEVD_Script_${name}_TT`))}>
              {t(`EMEVD_Script_${name}`, count)}
            </span>
          {/if}
        {/each}
      </div>
      <ContextMenu items={menu} label={t('EMEVD_Script_Header')}>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="script"
          role="listbox"
          aria-label={t('EMEVD_Script_Header')}
          aria-multiselectable="true"
          aria-activedescendant={active === null ? `emevd-${view.view}-hat` : `emevd-${view.view}-${active}`}
          tabindex="0"
          bind:this={box}
          bind:clientHeight={height}
          onscroll={(event) => (scrolled = event.currentTarget.scrollTop)}
          onkeydown={key}
          onpointerdown={press}
          onclick={click}
          ondblclick={doubleClick}
          {@attach drag({
            start: (event) => !!hit(event.target)?.line && !(event.target as Element).closest('[data-toggle]'),
            data: (event) => {
              const line = hit(event.target)?.line
              if (!nested || !line) return undefined
              const many = selected.size > 1 && selected.has(line.line)
              const data: Dragged = { view: view.view, lines: many ? lines : [line.line] }
              return {
                data,
                label: many ? t('EMEVD_Script_Drag_Many', lines.length) : t('EMEVD_Script_Drag', line.name),
              }
            },
          })}
          {@attach drop({
            over: (data, { y }) => {
              place = nested && (isDragged(data) || isInstruction(data)) ? placeAt(y) : undefined
              return place !== undefined
            },
            leave: () => (place = undefined),
            drop: (data, { y }) => {
              const index = placeAt(y)
              if (index === undefined || !script) return
              if (isInstruction(data)) {
                const { event } = script
                const lines = { Instruction: data.instruction }
                run(api.call('emevd/lines/insert', { ...of, event, place: target(index), lines }))
              }
              if (!isDragged(data)) return
              run(api.call('emevd/lines/move', { ...of, lines: data.lines, place: target(index) }))
            },
          })}
        >
          <div
            class="sheet"
            bind:this={sheet}
            style:height="{HAT + tops.at(-1)! + (writing ? 9 : 0.5)}rem"
            style:padding-right="{hasComments || writing ? COMMENTS + 1.2 : 0.2}rem"
          >
            <div class="blocks" style:min-width="{margin + 18}rem">
              <div
                class={['hat', { selected: !lines.length, place: place === -1 }]}
                id="emevd-{view.view}-hat"
                role="option"
                aria-selected={!lines.length}
                data-index="-1"
                style:left="{numbers}rem"
                style:height="{HAT - 0.4}rem"
                {@attach tooltip(t('EMEVD_Script_Hat_TT'))}
              >
                <div>
                  {t('EMEVD_Script_Hat_Title', script.id)}
                  <span class="alias">{script.name ?? ''}</span>
                </div>
                <div class="rest">
                  {t('EMEVD_Script_Hat_Rest', restName(script.rest))}
                  {#if script.slots.length}
                    <span>{t('EMEVD_Script_Hat_Params')}</span>
                    {#each script.slots as slot (slot)}<span class="slot">{slot}</span>{/each}
                  {/if}
                </div>
              </div>
              {#each arms as { row, index } (index)}
                <div
                  class={['arm', row.dimmed && 'dimmed']}
                  style:left="{indent(index)}rem"
                  style:top="{HAT + tops[index]! + 1}rem"
                  style:height="{tops[row.endRow!]! - tops[index]! - 0.9}rem"
                  style:background={blockColor(script.lines[row.line]!)}
                ></div>
              {/each}
              {#each brackets as { from, to, lane, isGoto, broken, top, bottom } (`${from}/${to}`)}
                {const x = $derived(numbers + (lanes - 1 - Math.min(lane, lanes - 1)) * LANE + 0.15)}
                <div
                  class={['bracket', broken ? 'broken' : isGoto && 'goto']}
                  style:left="{x}rem"
                  style:width="{margin - x}rem"
                  style:top="{HAT + tops[top]! + 0.8}rem"
                  style:height="{tops[bottom]! - tops[top]! + (isGoto ? 0 : 0.8)}rem"
                ></div>
              {/each}
              {#each shown as { row, index } (index)}
                {const line = $derived(script.lines[row.line]!)}
                {const left = $derived(indent(index))}
                <div
                  class={['row', row.kind, row.dimmed && 'dimmed', place === index && 'place']}
                  id={isLine(row) ? `emevd-${view.view}-${line.line}` : undefined}
                  role={isLine(row) ? 'option' : 'presentation'}
                  aria-selected={isLine(row) ? selected.has(line.line) : undefined}
                  data-index={index}
                  style:top="{HAT + tops[index]!}rem"
                  style:height="{tops[index + 1]! - tops[index]! - GAP}rem"
                  style:padding-left="{left}rem"
                >
                  {#if isLine(row)}
                    <span class="number">{row.line}</span>
                    {#if row.conditionOf !== null}
                      <span
                        class="strip"
                        style:left="{left - 0.55}rem"
                        style:background={blockColor(script.lines[script.rows[row.conditionOf]!.line]!)}
                      ></span>
                    {/if}
                    <Block
                      {line}
                      {row}
                      names={settings.values.EmevdEditor_Show_Arg_Names ?? true}
                      selected={selected.has(line.line)}
                      active={active === line.line}
                    />
                  {:else if row.kind === 'Default'}
                    <div
                      class="default"
                      style:background={blockColor(line)}
                      {@attach tooltip(t('EMEVD_Script_Default_TT'))}
                    >
                      {t('EMEVD_Script_Default')}
                    </div>
                  {:else}
                    <div
                      class="foot"
                      style:background={blockColor(line)}
                      {@attach tooltip(t('EMEVD_Script_Foot_TT'))}
                    ></div>
                  {/if}
                </div>
              {/each}
              <div class="comments" style:left="calc(100% + 1rem)">
                {@render bubble(script.event, undefined, script.comment, 0.1, HAT - 0.5)}
                {#each shown as { row, index } (index)}
                  {#if isLine(row)}
                    {const line = $derived(script.lines[row.line]!)}
                    {@render bubble(line.line, line, line.comment, HAT + tops[index]!, 1.6)}
                  {/if}
                {/each}
              </div>
            </div>
          </div>
        </div>
      </ContextMenu>
    {/if}
  </div>
{/if}

{#if changing}
  {const { line, offset, sets, anchor } = $derived(changing)}
  {#key `${line}/${offset}`}
    <ValuePopup
      {api}
      view={view.view}
      {line}
      {offset}
      {sets}
      {anchor}
      catalog={catalog.value}
      onclose={() => (changing = undefined)}
    />
  {/key}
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
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .count {
    align-self: center;
    color: var(--kit-muted);
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.8rem;
    padding: 0 0.5rem 0.3rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .script {
    flex: 1;
    min-height: 0;
    overflow: auto;
    user-select: none;
  }

  .script:focus-visible {
    outline: 1px solid var(--kit-line);
    outline-offset: -1px;
  }

  .sheet {
    box-sizing: border-box;
    width: max-content;
    min-width: 100%;
  }

  .blocks {
    position: relative;
  }

  .hat {
    position: absolute;
    top: 0.1rem;
    right: 0;
    box-sizing: border-box;
    padding: 0.3rem 0.6rem;
    overflow: hidden;
    border-radius: 10px 10px 0 0;
    background: #8c334d;
    color: white;
    line-height: 1.3rem;
    white-space: nowrap;
  }

  .hat.selected {
    box-shadow: inset 0 0 0 2px white;
  }

  .alias {
    margin-left: 0.4rem;
    color: var(--ImGui_AliasName_Text);
  }

  .rest {
    display: flex;
    gap: 0.4rem;
    color: rgb(255 255 255 / 70%);
  }

  .slot {
    padding: 0 0.4rem;
    border-radius: 1rem;
    background: #f2bf40;
    color: black;
  }

  .arm {
    position: absolute;
    width: 0.65rem;
  }

  .row {
    position: absolute;
    right: 0;
    left: 0;
    box-sizing: border-box;
  }

  .dimmed {
    filter: grayscale(1) brightness(0.65);
  }

  .hat.place,
  .row.place {
    outline: 2px solid var(--ImGui_AliasName_Text);
  }

  .number {
    position: absolute;
    left: 0.1rem;
    color: var(--kit-muted);
    line-height: 1.6rem;
  }

  .strip {
    position: absolute;
    top: 0;
    bottom: -0.15rem;
    width: 0.2rem;
  }

  .default {
    width: max-content;
    height: 100%;
    padding: 0 0.5rem;
    border-radius: 0 3px 3px 0;
    color: white;
    line-height: 1.35rem;
  }

  .foot {
    width: 10rem;
    max-width: 100%;
    height: 100%;
    border-radius: 0 0 4px 4px;
  }

  .bracket {
    position: absolute;
    box-sizing: border-box;
    border: 1.5px solid #d9a64d;
    border-right: 0;
    pointer-events: none;
  }

  .goto {
    border-color: #8cbff2;
  }

  .broken {
    border-color: #f24d4d;
  }

  .comments {
    position: absolute;
    top: 0;
  }

  .bubble,
  .writing {
    position: absolute;
    left: 0;
  }

  .bubble {
    box-sizing: border-box;
    padding: 0 0.5rem;
    overflow: hidden;
    border: 0;
    border-radius: 6px;
    background: #f7e68c;
    color: #1a170d;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bubble.selected {
    box-shadow: inset 0 0 0 2px white;
  }

  .writing {
    z-index: 1;
    background: var(--ImGui_PopupBg);
  }

  .writing span {
    color: var(--kit-muted);
  }
</style>
