<!-- The fields of one argument: its value, the parameter of the event that sets it, and what it means or refers to. The
     properties have them for each argument, and the blocks in a box over a value. -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import {
    Combo,
    ContextMenu,
    Icon,
    IconButton,
    NumberField,
    Select,
    t,
    tooltip,
    type Anchor,
    type MenuItem,
  } from '$lib/kit'
  import { PickValue } from '$lib/references'
  import { navigate } from '$lib/shell'
  import type { EmevdCatalog, EmevdSlotChoice } from '../../../bindings/ed-emevd/emevd_core'
  import type { EmevdArgProperties, EmevdLineProperties } from '../../../bindings/ed-emevd/ui'
  import { run } from './shared.svelte'
  import { newValue, setValue } from './values'

  interface Props {
    api: ProjectApi
    view: number
    line: EmevdLineProperties
    arg: EmevdArgProperties
    catalog: EmevdCatalog | undefined
  }

  let { api, view, line, arg, catalog }: Props = $props()

  const target = $derived({ line: line.line, offset: arg.offset })
  type Target = typeof target
  const set = async (text: string, { line, offset }: Target) =>
    void (await setValue(api, view, line, offset, newValue(arg, text)))

  const values = $derived(arg.enum === null ? [] : (catalog?.enums.find(({ key }) => key === arg.enum)?.values ?? []))
  const NONE = ''
  const NEW = 'new'
  const slots = $derived([
    { value: NONE, label: t('EMEVD_Edit_Slot_None') },
    ...line.slots
      .filter(({ size }) => size === arg.size)
      .map(({ source, name }) => ({ value: String(source), label: name })),
    { value: NEW, label: t('EMEVD_Edit_Slot_New', arg.newSlot) },
  ])
  const setSlot = (value: string, { line, offset }: Target) => {
    const slot: EmevdSlotChoice = value === NONE ? 'None' : value === NEW ? 'New' : { At: Number(value) }
    return api.call('emevd/slot/set', { view, line, offset, slot })
  }

  async function follow(commands: string[]) {
    for (const command of commands) await navigate(command, api.id)
  }

  let refers = $state<HTMLElement>()
  let picking = $state.raw<{ anchor: HTMLElement | Anchor; target: Target; title: string }>()
  const menu = (): MenuItem[] => {
    const { link, pick } = arg
    if (!pick) return []
    const at = target
    const items: MenuItem[] = link
      ? [
          {
            label: t('EMEVD_Picker_Go_To', arg.text),
            tip: link.tip,
            onselect: () => run(follow(link.commands)),
          },
          '-',
        ]
      : []
    if (pick.unavailable === null) {
      const title = t('EMEVD_Picker_Title', pick.title)
      return [...items, { label: title, onselect: () => (picking = { anchor: refers!, target: at, title }) }]
    }
    items.push({ heading: pick.unavailable })
    const map = pick.loadMap
    if (map !== null) {
      items.push({
        label: t('EMEVD_Picker_Load_Map', map),
        tip: t('EMEVD_Picker_Load_Map_TT'),
        onselect: () => run(follow([`map/load/${map}`])),
      })
    }
    return items
  }
  const source = $derived(
    [
      arg.roleName === null ? '' : t('EMEVD_Role_Source_TT', arg.roleName, arg.roleSource ?? '-'),
      arg.pick ? t('EMEVD_Picker_Hint_TT') : '',
    ]
      .filter(Boolean)
      .join('\n\n'),
  )
</script>

<div class="fields">
  <div class="pair">
    {#if arg.slot !== null}
      <span class="slot" {@attach tooltip(t('EMEVD_Properties_Arg_Param_TT', arg.text))}>{arg.slot}</span>
    {:else}
      <NumberField value={arg.text} {target} oncommit={set} label={arg.name} />
    {/if}
    <Select
      value={arg.slotSource === null ? NONE : String(arg.slotSource)}
      text={arg.slot ?? undefined}
      options={slots}
      {target}
      onselect={setSlot}
      label={t('EMEVD_Edit_Slot')}
      tip={t('EMEVD_Edit_Slot_TT')}
    />
  </div>
  {#if arg.enum !== null && arg.slot === null}
    <Combo
      value={arg.text}
      text={arg.valueName ?? t('EMEVD_Edit_Enum_Unnamed', arg.text)}
      options={values.map(({ value, name }) => ({
        value: String(value),
        label: name ? `${value}: ${name}` : `${value}`,
      }))}
      {target}
      onselect={set}
      label={arg.enumName ?? arg.name}
      tip={arg.enumName ?? undefined}
    />
  {:else if arg.enum !== null}
    <span class="meaning">{arg.valueName ?? t('EMEVD_Properties_Enum_Unknown')}</span>
  {:else if arg.refers !== null}
    <ContextMenu items={menu} label={arg.name}>
      <div class="refers" bind:this={refers}>
        {#if arg.link}
          {const { commands, tip } = $derived(arg.link)}
          <IconButton icon="Link" plain label={tip} onclick={() => run(follow(commands))} />
        {/if}
        {#if arg.talkLink}
          {const { commands, tip } = $derived(arg.talkLink)}
          <IconButton icon="CommentO" plain label={tip} onclick={() => run(follow(commands))} />
        {/if}
        {#if arg.warning !== null}
          <span
            class="warning"
            role="img"
            aria-label={arg.warning}
            {@attach tooltip({ text: arg.warning, wide: true })}
          >
            <Icon name="ExclamationTriangle" />
          </span>
        {/if}
        <span class="meaning" {@attach tooltip({ text: source, wide: true })}>{arg.refers}</span>
        {#if arg.pick}
          <IconButton
            icon="List"
            plain
            label={t('EMEVD_Picker_Title', arg.pick.title)}
            tip={arg.pick.unavailable ?? undefined}
            disabled={arg.pick.unavailable !== null}
            onclick={() =>
              (picking = { anchor: refers!, target, title: t('EMEVD_Picker_Title', arg.pick?.title ?? '') })}
          />
        {/if}
      </div>
    </ContextMenu>
  {/if}
</div>
{#if picking}
  {const { target, anchor, title } = $derived(picking)}
  <PickValue
    read={(search, first, count) => api.call('emevd/choices', { ...target, search, exact: false, first, count })}
    label={title}
    {anchor}
    onpick={(value) => run(api.call('emevd/pick', { view, ...target, value: Number(value) }))}
    onclose={() => (picking = undefined)}
  />
{/if}

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }

  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1.8fr) minmax(0, 1fr);
    gap: 0.3rem;
  }

  .slot {
    align-self: center;
    justify-self: start;
    padding: 0 0.5rem;
    border-radius: 1rem;
    background: #f2bf40;
    color: black;
  }

  .refers {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .meaning {
    flex: 1;
    min-width: 0;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
</style>
