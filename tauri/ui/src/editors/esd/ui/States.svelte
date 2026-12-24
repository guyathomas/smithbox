<!-- The machine that this view shows, as blocks (`EsdStateView.cs`): its states with their commands and transitions, one after
     the other or as nested code, and the comments beside them. Only the rows in sight are there. -->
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
  import type { EsdBlockAt, EsdBlockRow, EsdCommandPlace, NewEsdCommand } from '../../../bindings/ed-esd/ui'
  import { followSearches } from '../tools/asked.svelte'
  import { isCommand, isExpression } from '../tools/state.svelte'
  import Block from './Block.svelte'
  import { atOf, blockColor, GAP, isSame, lineOf, nextMatch, rowAt, shortened, step, topsOf } from './format'
  import { blockItems, item, settingKeys, viewItems, type BlockActions } from './menus'
  import Picker, { type Pick } from './Picker.svelte'
  import { panelOutdated, run, statesOutdated, useCatalog, useChoices, useEsd } from './shared.svelte'
  import TextPopup from './TextPopup.svelte'
  import ValuePopup from './ValuePopup.svelte'

  const esd = useEsd()
  followSearches(esd)
  const { api, view } = esd
  const of = $derived({ view: view.view })
  const panel = $derived(esd.panel)
  const settings = settingsOf(settingKeys)
  const catalog = useCatalog(esd)
  const choices = useChoices(esd)
  const code = $derived(settings.values.EsdEditor_Code_View ?? true)
  const names = $derived(settings.values.EsdEditor_States_Display_Id_Names ?? true)
  const answer = resource(() => api.call('esd/view/states', { ...of, code, names }), {
    outdated: statesOutdated(api.id, () => view.view),
  })
  const details = resource(() => api.call('esd/details', of), { outdated: panelOutdated(api.id, () => view.view) })

  const states = $derived(answer.value)
  const rows = $derived(states?.rows ?? [])
  // Between two answers the panel can be ahead of the blocks
  const selected = $derived(states && panel?.machine === states.machine ? panel.block : null)
  const at = $derived(rows.findIndex((row) => isSame(atOf(row), selected)))
  const chosen = $derived<EsdBlockRow | undefined>(rows[at])

  /* Where everything is, in rem */

  const tops = $derived(topsOf(rows))
  const hasComments = $derived(
    !!settings.values.EsdEditor_Show_Comments && rows.some(({ comment }) => comment !== null),
  )
  const COMMENTS = 17
  const MARGIN = 0.4

  let box = $state<HTMLElement>()
  let sheet = $state<HTMLElement>()
  let scrolled = $state(0)
  let height = $state(0)
  const rem = $derived.by(() => {
    void height
    return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16
  })
  const first = $derived(rowAt(tops, scrolled / rem))
  const last = $derived(rowAt(tops, (scrolled + height) / rem))
  const shown = $derived(rows.slice(first, last + 1).map((row, index) => ({ row, index: first + index })))
  /** The transitions that reach into what is in sight: their left side goes from the head to the foot. */
  const arms = $derived(
    rows.flatMap((row, index) =>
      row.kind === 'Condition' && row.endRow !== null && row.endRow >= first && index <= last
        ? [{ row, index, endRow: row.endRow }]
        : [],
    ),
  )
  const indent = (row: EsdBlockRow) => MARGIN + row.depth * 1.2

  /** As little as it takes, or to the upper third when it is far away. */
  function showRow(index: number) {
    if (!box || index < 0) return
    const top = tops[index]! * rem
    const bottom = tops[index + 1]! * rem
    const { scrollTop, clientHeight } = box
    if (bottom < scrollTop || top > scrollTop + clientHeight) box.scrollTop = Math.max(0, top - clientHeight / 3)
    else if (top < scrollTop) box.scrollTop = top
    else if (bottom > scrollTop + clientHeight) box.scrollTop = bottom - clientHeight
  }
  const jump = () => showRow(at)
  // What was shown last, so that an edit elsewhere doesn't scroll back to the selection
  let before: { file?: number; machine?: string; block?: EsdBlockAt | null } = {}
  $effect(() => {
    if (!states || !box || !height || !panel || panel.machine !== states.machine) return
    const now = { file: panel.file?.file, machine: states.machine, block: selected }
    const isOther = now.machine !== before.machine || now.file !== before.file
    if (!isOther && (isSame(now.block, before.block) || now.block === before.block)) return
    // The blocks may not have the new one yet
    if (selected && at < 0) return
    before = now
    if (at >= 0) void tick().then(() => showRow(at))
    else if (isOther) box.scrollTop = 0
  })

  /* What is done to the blocks */

  const select = (block: EsdBlockAt | null) => run(esd.select(block))
  async function goTo() {
    // With what was typed last
    const now = await api.call('esd/view/states', { ...of, code, names })
    const found = now?.matches && nextMatch(now.matches, at)
    const block = found == null ? undefined : atOf(now!.rows[found])
    if (block) await esd.select(block)
  }
  const back = $derived(panel?.canGoBack ? () => run(api.call('esd/view/back', of)) : undefined)
  function follow(row: EsdBlockRow | undefined) {
    if (row?.kind === 'Command' && row.callee !== null) run(esd.goMachine(row.callee))
    if (row?.kind === 'Condition' && row.target !== null) run(esd.goState(row.target))
  }

  /** Where the menu was opened, for a box that it opens. */
  let place: Anchor = { left: 0, top: 0, right: 0, bottom: 0 } as Anchor
  type Asked =
    | { kind: 'value'; block: EsdBlockAt; arg: number | null; path: number[]; isShared: boolean; anchor: Anchor }
    | { kind: 'text'; block: EsdBlockAt; arg: number | null; isShared: boolean; anchor: Anchor }
    | { kind: 'target'; block: EsdBlockAt; target: string | null; canBeNone: boolean; anchor: Anchor }
    | { kind: 'command'; block: EsdBlockAt; place: EsdCommandPlace; anchor: Anchor }
  let asked = $state.raw<Asked>()
  const isSharedRow = (row: EsdBlockRow | undefined) => row?.kind === 'Condition' && row.shared > 1

  const actionsOf = (row: EsdBlockRow, block: EsdBlockAt): BlockActions => ({
    edit: (edit) => run(esd.edit(block, edit)),
    addCommand: (where) => (asked = { kind: 'command', block, place: where, anchor: place }),
    editText: (arg) => (asked = { kind: 'text', block, arg, isShared: isSharedRow(row), anchor: place }),
  })
  function itemsOf(row: EsdBlockRow | undefined): MenuItem[] {
    const block = atOf(row)
    if (!row || !block || (row.kind !== 'State' && row.kind !== 'Command' && row.kind !== 'Condition')) return []
    const now = details.value
    const ofBlock = now && now.kind !== 'Machine' && isSame(now.block, block) ? now : undefined
    const args =
      row.kind === 'Command'
        ? row.args.map((chip, index) => ({
            name: (ofBlock?.kind === 'Command' && ofBlock.args[index]?.name) || `arg${index}`,
            text: shortened(lineOf(chip), 40),
          }))
        : []
    const about = {
      kind: row.kind,
      isDes: panel?.isDes ?? false,
      details: ofBlock,
      args,
      machines: choices.value?.machines ?? [],
    }
    return blockItems(about, actionsOf(row, block))
  }

  const commands = $derived.by((): (Pick & { command: NewEsdCommand })[] => {
    const isDes = panel?.isDes ?? false
    const none = { onpick: () => {} }
    const known = (catalog.value?.commands ?? []).map(({ bank, id, name, tip, seen }) => ({
      ...none,
      id: `${bank}:${id}`,
      label: name,
      tip,
      dim: !seen,
      command: { kind: 'Known', bank, id } as const,
    }))
    if (isDes) return known
    const calls = (choices.value?.machines ?? []).map(({ id, label }) => ({
      ...none,
      id: `6:${id}`,
      label: t('ESD_Command_Call', label),
      tip: t('ESD_Edit_Call_Machine_TT'),
      command: { kind: 'Call', machine: id, withArgs: false } as const,
    }))
    const back = {
      ...none,
      id: '7:-1',
      label: t('ESD_Command_Return'),
      tip: t('ESD_States_Return_TT'),
      command: { kind: 'Return' } as const,
    }
    return [back, ...calls, ...known]
  })
  const NONE = 'none'
  const targets = (block: EsdBlockAt, canBeNone: boolean): Pick[] => [
    ...(canBeNone
      ? [
          {
            id: NONE,
            label: t('ESD_Edit_Target_None'),
            onpick: () => run(esd.edit(block, { kind: 'SetTarget', state: null })),
          },
        ]
      : []),
    ...(choices.value?.states ?? []).map(({ id, label }) => ({
      id,
      label,
      onpick: () => run(esd.edit(block, { kind: 'SetTarget', state: id })),
    })),
  ]

  const addState = () => run(esd.edit(null, { kind: 'AddState' }))
  const duplicate = () => run(esd.edit(null, { kind: 'Duplicate' }))
  const remove = () => run(esd.edit(null, { kind: 'Delete' }))
  const deleteRefusal = $derived(
    details.value?.kind === 'State' && isSame(details.value.block, selected) ? details.value.deleteRefusal : null,
  )
  const cog = (): MenuItem[] => [
    item('ESD_States_Back', () => back?.(), { disabled: !back }),
    item('ESD_Filter_Go_To', () => run(goTo()), { disabled: !states?.matches }),
    { label: t('ESD_Cog_Jump_To_Selection'), tip: t('ESD_States_Jump_TT'), disabled: at < 0, onselect: jump },
    '-',
    item('ESD_Edit_Add_State', addState, { disabled: !states }),
    item('ESD_States_Duplicate_Block', duplicate, { disabled: at < 0 }),
    item('ESD_States_Delete_Block', remove, { disabled: deleteRefusal ?? at < 0, danger: true }),
    '-',
    ...viewItems(settings),
  ]
  const setPlace = () => {
    const element = box?.querySelector('[aria-selected="true"]')
    if (element) place = element.getBoundingClientRect()
  }
  defineMenus({
    editor: 'esd',
    edit: () => {
      setPlace()
      return itemsOf(chosen)
    },
    view: () => viewItems(settings),
  })

  const context = 'esd/states'
  const onBlock = (act: () => void) => () => (at >= 0 && !isDialogOpen() ? act() : false)
  defineShortcuts([
    { id: 'Delete', context, run: onBlock(remove) },
    { id: 'Duplicate', context, run: onBlock(duplicate) },
    { id: 'Reorder_Up', context, repeat: true, run: onBlock(() => run(esd.edit(null, { kind: 'MoveUp' }))) },
    { id: 'Reorder_Down', context, repeat: true, run: onBlock(() => run(esd.edit(null, { kind: 'MoveDown' }))) },
  ])

  /* Comments */

  let writing = $state.raw<{ block: EsdBlockAt; text: string }>()
  let area = $state<ReturnType<typeof TextArea>>()
  // The block may be gone, or another machine shown. What was typed is kept then: the field applies when it goes away
  $effect(() => {
    const block = writing?.block
    if (block && states && !rows.some((row) => isSame(atOf(row), block))) writing = undefined
  })
  async function write(row: EsdBlockRow) {
    const block = atOf(row)
    if (!block) return
    writing = { block, text: row.comment ?? '' }
    if (!settings.values.EsdEditor_Show_Comments) settings.set({ EsdEditor_Show_Comments: true })
    await tick()
    area?.focus()
  }
  const setComment = (text: string, block: number) => api.startTask('esd/comment/set', { block, text }).done
  const commentItems = (row: EsdBlockRow): MenuItem[] => [
    {
      label: t(row.comment === null ? 'ESD_Comment_Add' : 'ESD_Comment_Edit'),
      tip: t('ESD_Comment_Add_TT'),
      onselect: () => void write(row),
    },
    ...(row.comment === null
      ? []
      : [{ label: t('ESD_Comment_Remove'), onselect: () => run(setComment('', row.block!)) }]),
  ]
  const firstLine = (text: string) => {
    const [line = '', ...more] = text.split(/\r?\n/)
    return more.join('').trim() ? `${line}…` : line
  }

  /* The mouse and the keys */

  function rowOf(target: EventTarget | null): EsdBlockRow | undefined {
    const element = (target as Element | null)?.closest<HTMLElement>('[data-index]')
    const row = element && rows[Number(element.dataset.index)]
    // The foot belongs to its transition
    return row && row.kind === 'ConditionEnd' ? rows[row.startRow] : (row ?? undefined)
  }
  /** The part of an expression that an element shows. */
  function partOf(target: EventTarget | null) {
    const chip = (target as Element | null)?.closest<HTMLElement>('[data-path]')
    if (!chip) return undefined
    const { path, arg, value } = chip.dataset
    return {
      chip,
      path: JSON.parse(path!) as number[],
      arg: arg === undefined ? null : Number(arg),
      isValue: value !== undefined,
    }
  }

  function press(event: PointerEvent) {
    if (event.button === 1) return
    const row = rowOf(event.target)
    if (event.button === 2) place = new DOMRect(event.clientX, event.clientY, 0, 0)
    if (!row) {
      if (event.target === box || event.target === sheet) select(null)
      return
    }
    const block = atOf(row)
    // A click on the machine shows the properties of it
    if (!block) return row.kind === 'Function' ? select(null) : undefined
    if (!isSame(block, selected)) select(block)
  }

  function click(event: MouseEvent) {
    const row = rowOf(event.target)
    const block = atOf(row)
    if (!row || !block) return
    const target = (event.target as Element).closest('[data-target]')
    if (target && row.kind === 'Condition') {
      const anchor = target.getBoundingClientRect()
      asked = { kind: 'target', block, target: row.target, canBeNone: row.hasSubconditions, anchor }
      return
    }
    const part = partOf(event.target)
    if (!part?.isValue) return
    const { arg, path, chip } = part
    asked = { kind: 'value', block, arg, path, isShared: isSharedRow(row), anchor: chip.getBoundingClientRect() }
  }
  function doubleClick(event: MouseEvent) {
    asked = undefined
    follow(rowOf(event.target))
  }

  function menu(event: MouseEvent): MenuItem[] {
    const isKey = event.target === box && event.button !== 2
    if (isKey) setPlace()
    const comment = (event.target as Element).closest<HTMLElement>('[data-comment]')
    const row = comment ? rows[Number(comment.dataset.comment)] : isKey ? chosen : rowOf(event.target)
    if (row && comment) return commentItems(row).toReversed()
    if (!row || !atOf(row)) return states ? [item('ESD_Edit_Add_State', addState)] : []
    return [...itemsOf(row), '-', ...commentItems(row)]
  }

  function key(event: KeyboardEvent) {
    if (event.target !== box || event.altKey || event.ctrlKey || event.metaKey) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const next = step(rows, at, event.key === 'ArrowDown')
      if (next !== undefined) select(atOf(rows[next])!)
    } else if (event.key === 'Enter') follow(chosen)
    else if (event.key === 'Backspace') back?.()
    else if (event.key === 'F2' && chosen) {
      setPlace()
      if (chosen.kind === 'Condition') actionsOf(chosen, atOf(chosen)!).editText(null)
      else if (chosen.kind === 'Command' && chosen.args.length) actionsOf(chosen, atOf(chosen)!).editText(0)
    } else return
    event.preventDefault()
    event.stopPropagation()
  }

  /* Dragging a command to another place, and what the palette has */

  interface Moved {
    view: number
    moved: EsdBlockAt
  }
  const isMoved = (data: unknown): data is Moved =>
    typeof data === 'object' && data !== null && 'moved' in data && 'view' in data && data.view === view.view

  /** Where something would go that is let go at a place. */
  function dropAt(data: unknown, { x, y }: { x: number; y: number }) {
    const element = document.elementFromPoint(x, y)
    const row = rowOf(element)
    const block = atOf(row)
    if (!row || !block) return undefined
    const index = rows.indexOf(row)
    if (isCommand(data) || isMoved(data)) return { index, block }
    if (!isExpression(data)) return undefined
    const part = partOf(element)
    if (part) return { index, block, part }
    return row.kind === 'Condition' ? { index, block } : undefined
  }
  let over = $state.raw<{ index: number; path?: string }>()
</script>

{#snippet bubble(row: EsdBlockRow, index: number)}
  {#if writing && isSame(writing.block, atOf(row))}
    <div
      class="writing"
      style:top="{tops[index]}rem"
      style:width="{COMMENTS}rem"
      onfocusout={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) writing = undefined
      }}
    >
      <TextArea
        bind:this={area}
        value={writing.text}
        target={writing.block.block}
        rows={5}
        label={t('ESD_Comment_Edit')}
        oncommit={(text, block) => run(setComment(text, block))}
      />
      <span>{t('ESD_Comment_Hint')}</span>
    </div>
  {:else if row.comment !== null && hasComments}
    <button
      class={['bubble', { selected: index === at }]}
      style:top="{tops[index]}rem"
      style:width="{COMMENTS}rem"
      data-comment={index}
      onclick={() => (select(atOf(row)!), void write(row))}
      {@attach tooltip({ text: t('ESD_Comment_Bubble_TT', row.comment), wide: true })}
    >
      {firstLine(row.comment)}
    </button>
  {/if}
{/snippet}

{#snippet note(key: string, text: string, isWarning = false)}
  <span class={[isWarning && 'warning']} {@attach tooltip({ text: t(`${key}_TT`), wide: true })}>{text}</span>
{/snippet}

{#if (esd.answer.error && !panel) || (answer.error && !states)}
  <ErrorPanel error={esd.answer.error ?? answer.error} onretry={() => (esd.answer.refresh(), answer.refresh())} />
{:else if panel}
  <div class="panel">
    <div class="bar">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
      <div class="search">
        <SearchField
          value={panel.stateSearch.text}
          exact={panel.stateSearch.exact}
          onfilter={(text, exact) => esd.search('States', text, exact)}
          onleave={() => run(goTo())}
          label={t('ESD_States_Header')}
          placeholder={t('ESD_Filter_Hint')}
          tip={t('ESD_Filter_TT', '+', '|')}
        />
      </div>
      <Button disabled={!states?.matches} onclick={() => run(goTo())} tip={t('ESD_Filter_Go_To_TT')}>
        {t('ESD_Filter_Go_To')}
      </Button>
      {#if states?.matches}
        <span class={['count', !states.matches.length && 'warning']} role="status">
          {t('ESD_Filter_Matches', states.matches.length)}
        </span>
      {/if}
      <IconButton
        icon="ArrowLeft"
        label={t('ESD_States_Back')}
        tip={t('ESD_States_Back_TT')}
        disabled={!back}
        onclick={() => back?.()}
      />
      <IconButton
        icon="Plus"
        label={t('ESD_Edit_Add_State')}
        tip={t('ESD_Edit_Add_State_TT')}
        disabled={!states}
        onclick={addState}
      />
      <IconButton
        icon="Clone"
        label={t('ESD_States_Duplicate_Block')}
        tip={t('ESD_States_Duplicate_Block_TT')}
        disabled={at < 0}
        onclick={duplicate}
      />
      <IconButton
        icon="Crosshairs"
        label={t('ESD_Cog_Jump_To_Selection')}
        tip={t('ESD_States_Jump_TT')}
        disabled={at < 0}
        onclick={jump}
      />
    </div>
    {#if !states}
      <EmptyState title={t('ESD_States_No_Machine')} />
    {:else}
      <div class="summary">
        <span>{t('ESD_States_Summary', states.title, states.stateCount)}</span>
        {#if states.called}{@render note('ESD_States_Called_By', t('ESD_States_Called_By', states.called))}{/if}
        {#if states.unreached}{@render note('ESD_States_Unreached', t('ESD_States_Unreached', states.unreached))}{/if}
        {#if code && states.rawJumps}{@render note('ESD_Code_Raw', t('ESD_Code_Raw', states.rawJumps), true)}{/if}
        {#if !states.hasCatalog}{@render note('ESD_States_No_Catalogue', t('ESD_States_No_Catalogue'))}{/if}
        {#if states.problemCount}
          {const more = $derived(states.problemCount > states.problems.length ? ['…'] : [])}
          <span class="warning" {@attach tooltip({ text: [...states.problems, ...more].join('\n'), wide: true })}>
            {t('ESD_States_Problems', states.problemCount)}
          </span>
        {/if}
      </div>
      <ContextMenu items={menu} label={t('ESD_States_Header')}>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="states"
          role="listbox"
          aria-label={t('ESD_States_Header')}
          aria-activedescendant={at < 0 ? undefined : `esd-${view.view}-${at}`}
          tabindex="0"
          bind:this={box}
          bind:clientHeight={height}
          onscroll={(event) => (scrolled = event.currentTarget.scrollTop)}
          onkeydown={key}
          onpointerdown={press}
          onclick={click}
          ondblclick={doubleClick}
          {@attach drag({
            start: (event) => rowOf(event.target)?.kind === 'Command',
            data: (event) => {
              const row = rowOf(event.target)
              if (row?.kind !== 'Command') return undefined
              const data: Moved = { view: view.view, moved: atOf(row)! }
              return { data, label: t('ESD_Edit_Drag_Command', row.name) }
            },
          })}
          {@attach drop({
            over: (data, place) => {
              const to = dropAt(data, place)
              over = to && { index: to.index, path: to.part && JSON.stringify([to.part.arg, to.part.path]) }
              return !!to
            },
            leave: () => (over = undefined),
            drop: (data, place) => {
              const to = dropAt(data, place)
              if (!to) return
              const { block, part } = to
              if (isMoved(data)) run(esd.edit(data.moved, { kind: 'MoveTo', to: block }))
              else if (isCommand(data)) {
                run(esd.edit(block, { kind: 'AddCommand', command: data.command, place: 'Before' }))
              } else if (isExpression(data)) {
                const [arg, path] = part ? [part.arg, part.path] : [null, null]
                run(esd.edit(block, { kind: 'PutExpression', arg, path, expression: data.expression }))
              }
            },
          })}
        >
          <div
            class="sheet"
            bind:this={sheet}
            style:height="{tops.at(-1)! + (writing ? 9 : 1)}rem"
            style:padding-right="{hasComments || writing ? COMMENTS + 1.2 : 0.2}rem"
          >
            <div class="blocks">
              {#each arms as { row, index, endRow } (index)}
                <div
                  class={['arm', row.dimmed && 'dimmed']}
                  style:left="{indent(row)}rem"
                  style:top="{tops[index]! + 1}rem"
                  style:height="{tops[endRow]! - tops[index]! - 0.9}rem"
                  style:background={blockColor(row)}
                ></div>
              {/each}
              {#each shown as { row, index } (index)}
                {const block = $derived(atOf(row))}
                {const end = $derived(row.kind === 'ConditionEnd' ? rows[row.startRow] : undefined)}
                <div
                  class={['row', row.dimmed && 'dimmed', over?.index === index && 'place']}
                  id="esd-{view.view}-{index}"
                  role={block ? 'option' : 'presentation'}
                  aria-selected={block ? index === at : undefined}
                  data-index={index}
                  style:top="{tops[index]}rem"
                  style:height="{tops[index + 1]! - tops[index]! - GAP}rem"
                  style:padding-left="{indent(row)}rem"
                >
                  {#if end}
                    <div class="foot" style:background={blockColor(end)}></div>
                  {:else}
                    <Block {row} {code} selected={index === at} />
                  {/if}
                </div>
              {/each}
              <div class="comments" style:left="calc(100% + 1rem)">
                {#each shown as { row, index } (index)}{@render bubble(row, index)}{/each}
              </div>
            </div>
          </div>
        </div>
      </ContextMenu>
    {/if}
  </div>
{/if}

{#if asked}
  {const now = $derived(asked)}
  {const onclose = () => {
    // Another box can be open by now
    if (asked === now) asked = undefined
  }}
  {#key asked}
    {#if now.kind === 'value'}
      <ValuePopup {esd} {...now} {onclose} />
    {:else if now.kind === 'text'}
      <TextPopup {esd} {...now} catalog={catalog.value} {onclose} />
    {:else if now.kind === 'target'}
      <Picker
        title={t('ESD_Edit_Target_Header')}
        picks={targets(now.block, now.canBeNone)}
        chosen={now.target ?? NONE}
        anchor={now.anchor}
        {onclose}
      />
    {:else}
      <Picker
        title={t('ESD_Step_Insert_Command')}
        placeholder={t('ESD_Edit_Filter_Hint')}
        picks={commands.map((pick) => ({
          ...pick,
          onpick: () => run(esd.edit(now.block, { kind: 'AddCommand', command: pick.command, place: now.place })),
        }))}
        anchor={now.anchor}
        {onclose}
      />
    {/if}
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

  .states {
    flex: 1;
    min-height: 0;
    overflow: auto;
    user-select: none;
  }

  .states:focus-visible {
    outline: 1px solid var(--kit-line);
    outline-offset: -1px;
  }

  .sheet {
    box-sizing: border-box;
    width: max-content;
    min-width: 100%;
    padding-top: 0.2rem;
  }

  .blocks {
    position: relative;
    min-width: 24rem;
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

  .place {
    outline: 2px solid var(--ImGui_AliasName_Text);
  }

  .foot {
    width: 8rem;
    height: 100%;
    border-radius: 0 0 4px 4px;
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
    height: 1.6rem;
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
