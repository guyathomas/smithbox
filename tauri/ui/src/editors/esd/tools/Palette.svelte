<!-- Palette: all that a block can have (`EsdPaletteTool.cs`). A double click on a command adds it after the selected block, and
     a drag puts it, or a part of an expression, where it is let go. -->
<script lang="ts">
  import { drag, ErrorPanel, SearchField, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { KnownEsdCall } from '../../../bindings/ed-esd/ui'
  import { ApiError } from '$lib/api'
  import { isMatch } from '../ui/format'
  import { run, useCatalog, useChoices, useEsd } from '../ui/shared.svelte'
  import { formsOf, type Dragged, type PaletteGroup } from './state.svelte'
  import Tool from './Tool.svelte'

  const esd = useEsd()
  const { api, view } = esd
  const forms = $derived(formsOf(api.id, view.view))
  const filter = $derived(forms.palette)
  const catalog = useCatalog(esd)
  const choices = useChoices(esd)

  interface Item {
    label: string
    /** Its number in the game, or its type. */
    key: string
    tip: string
    data: Dragged
  }
  /** `x == 0`, with what stands on the right at first. */
  const OPERATORS = [
    [0x95, '==', 0],
    [0x96, '!=', 0],
    [0x93, '<', 0],
    [0x91, '<=', 0],
    [0x94, '>', 0],
    [0x92, '>=', 0],
    [0x98, '&&', 1],
    [0x99, '||', 0],
    [0x8c, '+', 0],
    [0x8e, '-', 0],
    [0x8f, '*', 1],
    [0x90, '/', 1],
  ] as const

  const groups = $derived.by((): { id: PaletteGroup; title: string; items: Item[] }[] => {
    const isDes = esd.panel?.isDes ?? false
    const command = ({ bank, id, name, tip }: KnownEsdCall): Item => ({
      label: name,
      key: `${bank}:${id}`,
      tip,
      data: { command: { kind: 'Known', bank, id } },
    })
    const back: Item = {
      label: t('ESD_Command_Return'),
      key: '7:-1',
      tip: t('ESD_States_Return_TT'),
      data: { command: { kind: 'Return' } },
    }
    const value = (label: string, key: string, tip: string, data: Dragged): Item => ({ label, key, tip: t(tip), data })
    const all: { id: PaletteGroup; title: string; items: Item[] }[] = [
      {
        id: 'Commands',
        title: t('ESD_PaletteTool_Commands'),
        items: [...(isDes ? [] : [back]), ...(catalog.value?.commands ?? []).map(command)],
      },
      {
        id: 'Calls',
        title: t('ESD_Edit_Call_Machine'),
        items: (choices.value?.machines ?? []).map(({ id, label }) => ({
          label: t('ESD_Command_Call', label),
          key: `6:${id}`,
          tip: t('ESD_States_Call_TT'),
          data: { command: { kind: 'Call', machine: id, withArgs: true } },
        })),
      },
      {
        id: 'Functions',
        title: t('ESD_PaletteTool_Functions'),
        items: (catalog.value?.functions ?? []).map(({ id, name, tip }) => ({
          label: name,
          key: `f${id}`,
          tip,
          data: { expression: { kind: 'Function', id } },
        })),
      },
      {
        id: 'Operators',
        title: t('ESD_PaletteTool_Operators'),
        items: OPERATORS.map(([op, sign, start]) =>
          value(`x ${sign} ${start}`, '', 'ESD_PaletteTool_Operator_TT', { expression: { kind: 'Operator', op } }),
        ),
      },
      {
        id: 'Values',
        title: t('ESD_PaletteTool_Values'),
        items: [
          value('0', 'int', 'ESD_PaletteTool_Value_TT', { expression: { kind: 'Int' } }),
          value('0.0f', 'float', 'ESD_PaletteTool_Value_TT', { expression: { kind: 'Float' } }),
          value('""', 'string', 'ESD_PaletteTool_Value_TT', { expression: { kind: 'Text' } }),
          ...Array.from({ length: Math.max(1, choices.value?.args ?? 1) }, (_, index) =>
            value(`arg${index}`, 'B8', 'ESD_PaletteTool_Arg_TT', { expression: { kind: 'Arg', index } }),
          ),
          value('CallStatus', 'B9', 'ESD_PaletteTool_Status_TT', { expression: { kind: 'CallStatus' } }),
        ],
      },
    ]
    const { text, exact } = filter
    return all
      .filter(({ id }) => !isDes || id !== 'Calls')
      .map((group) => ({ ...group, items: group.items.filter(({ label, key }) => isMatch(text, exact, [label, key])) }))
      .filter(({ items }) => items.length || !text.trim())
  })
  const isOpen = (id: PaletteGroup) => !!filter.text.trim() || forms.open.has(id)
  const toggle = (id: PaletteGroup, open: boolean) => {
    // The search opens all of them, which says nothing about the user
    if (filter.text.trim()) return
    if (open) forms.open.add(id)
    else forms.open.delete(id)
  }

  function insert({ data }: Item) {
    if (!('command' in data)) return
    if (!esd.panel?.block) {
      return report(new ApiError({ code: 'Invalid', message: t('ESD_PaletteTool_Select_Block'), details: null }))
    }
    run(esd.edit(null, { kind: 'AddCommand', command: data.command, place: 'Behind' }))
  }
</script>

<Tool hint={t('ESD_PaletteTool_Hint')}>
  {#if catalog.error}<ErrorPanel error={catalog.error} compact onretry={catalog.refresh} />{/if}
  {#if esd.panel?.machine == null}
    <p>{t('ESD_PaletteTool_No_File')}</p>
  {:else}
    {#if catalog.value === null}<p>{t('ESD_States_No_Catalogue')}</p>{/if}
    <SearchField
      value={filter.text}
      exact={filter.exact}
      onfilter={(text, exact) => void Object.assign(filter, { text, exact })}
      label={t('ESD_PaletteTool_Header')}
    />
    <div class="all">
      {#each groups as { id, title, items } (id)}
        <details open={isOpen(id)} ontoggle={(event) => toggle(id, event.currentTarget.open)}>
          <summary>{title}</summary>
          {#if isOpen(id)}
            {#each items as item (`${item.key}/${item.label}`)}
              <button
                type="button"
                ondblclick={() => insert(item)}
                onkeydown={(event) => {
                  if (event.key !== 'Enter' || event.repeat) return
                  event.preventDefault()
                  insert(item)
                }}
                {@attach drag({ data: () => ({ data: item.data, label: item.label }) })}
                {@attach tooltip({ text: item.tip, wide: true })}
              >
                <span class="kit-cut">{item.label} <span class="key">{item.key}</span></span>
              </button>
            {/each}
          {/if}
        </details>
      {/each}
    </div>
  {/if}
</Tool>

<style>
  .all {
    flex: 1 0 16rem;
    min-height: 0;
    overflow: auto;
    user-select: none;
  }

  summary {
    padding: 0.1rem 0.2rem;
    cursor: default;
  }

  button {
    display: flex;
    width: 100%;
    padding: 0.05rem 0.3rem 0.05rem 1.2rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  button:hover {
    background: var(--ImGui_Selection);
  }

  .key {
    color: var(--kit-muted);
  }
</style>
