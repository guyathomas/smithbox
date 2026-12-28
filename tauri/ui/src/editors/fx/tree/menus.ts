/** The menus of the parts of an effect (`FxEffectTree.cs`). */
import { t, type MenuItem } from '$lib/kit'
import type { FxActionChoice, FxClipboard, FxSlot, FxTreeEdit } from '../../../bindings/ed-fx/edits'
import type { FxTreeInfo, FxTreeItem } from '../../../bindings/ed-fx/ui_tree'
import { item, onOff, type More } from '../ui/menus'
import type { FxSettings } from '../ui/shared.svelte'

/** What can be done with a part. `item` is that of the row. */
export interface TreeActions {
  frame: () => void
  edit: (edit: FxTreeEdit) => void
  copy: (item: number) => void
  cut: (item: number) => void
  show: (node: number | null, how: 'Show' | 'Hide' | 'Solo') => void
  preview: (state: number) => void
  deleteState: (state: FxTreeItem) => void
  saveTemplate: (node: FxTreeItem) => void
  removeTemplate: (name: string) => void
  buildStarters: () => void
  editNote: (node: FxTreeItem) => void
  openEffect: (id: number) => void
  inline: (node: FxTreeItem) => void
  extract: (node: FxTreeItem) => void
}

/** What is known only once the menu is open. */
export interface Loaded {
  clipboard: FxClipboard | undefined
  templates: string[]
  slots: MenuItem[]
  choices: MenuItem[]
}

const text = (key: string, onselect: () => unknown, more: More = {}) => item(t(key), onselect, more)
const withTip = (key: string, onselect: () => unknown, more: More = {}) =>
  item(t(key), onselect, { tip: t(`${key}_TT`), ...more })

export const treeCog = (
  settings: FxSettings,
  show: (how: 'Show' | 'Hide') => void,
  disabled: string | boolean,
): MenuItem[] => [
  text('FX_Cog_Show_All_Nodes', () => show('Show'), { tip: t('FX_EffectTree_Show_All_TT'), disabled }),
  text('FX_Cog_Hide_All_Nodes', () => show('Hide'), { tip: t('FX_EffectTree_Hide_All_TT'), disabled }),
  '-',
  onOff(settings, 'FxEditor_EffectTree_Highlight_Selected', 'FX_Cog_Highlight_Selected'),
  onOff(settings, 'FxEditor_EffectTree_Show_Summaries', 'FX_Cog_Show_Summaries'),
  onOff(settings, 'FxEditor_EffectTree_Show_Checks', 'FX_Cog_Show_Checks'),
]

const isFirst = ({ index }: FxTreeItem) => index === 0
const isLast = ({ index, count }: FxTreeItem) => index === count - 1

function moves(part: FxTreeItem, { edit }: TreeActions, more: More = {}): MenuItem[] {
  const move = (step: number) => () => edit({ kind: 'move', item: part.item!, step })
  return [
    text('FX_EffectTree_Move_Up', move(-1), {
      shortcut: 'Reorder_Up',
      ...more,
      disabled: more.disabled || isFirst(part),
    }),
    text('FX_EffectTree_Move_Down', move(1), {
      shortcut: 'Reorder_Down',
      ...more,
      disabled: more.disabled || isLast(part),
    }),
  ]
}

function nodeMenu(node: FxTreeItem, info: FxTreeInfo, act: TreeActions, { clipboard, templates }: Loaded): MenuItem[] {
  const id = node.item!
  const disabled = !node.isEditable
  const copied = clipboard?.item
  const paste = (key: string, onselect: () => void, more: More) =>
    text(key, onselect, {
      ...more,
      ...(copied ? { tip: t(`${key}_TT`, copied) } : { disabled: t('FX_EffectTree_Paste_Empty') }),
    })
  const proxy = node.proxy
  const isOther = proxy?.canOpen ?? false
  return [
    withTip('FX_EffectTree_Copy', () => act.copy(id), { shortcut: 'Copy', disabled }),
    withTip('FX_EffectTree_Cut', () => act.cut(id), { disabled }),
    paste('FX_EffectTree_Paste_After', () => act.edit({ kind: 'pasteAfter', item: id }), {
      shortcut: 'Paste',
      disabled,
    }),
    paste('FX_EffectTree_Paste_Child', () => act.edit({ kind: 'pasteChild', node: id }), {}),
    '-',
    withTip('FX_EffectTree_Duplicate', () => act.edit({ kind: 'duplicate', item: id }), {
      shortcut: 'Duplicate',
      disabled,
    }),
    withTip('FX_EffectTree_Delete', () => act.edit({ kind: 'delete', item: id }), {
      shortcut: 'Delete',
      danger: true,
      disabled,
    }),
    ...moves(node, act, { disabled, ...(node.isLevel ? { tip: t('FX_EffectTree_Move_Lod_TT') } : {}) }),
    '-',
    {
      label: t('FX_EffectTree_Add_Template'),
      tip: t('FX_EffectTree_Add_Template_TT'),
      items: [
        ...(templates.length ? [] : [{ heading: t('FX_EffectTree_No_Templates') }]),
        ...templates.map((name) => item(name, () => act.edit({ kind: 'addTemplate', node: id, name }))),
        '-',
        withTip('FX_EffectTree_Build_Starters', act.buildStarters),
        ...(templates.length
          ? [
              {
                label: t('FX_EffectTree_Remove_Template'),
                tip: t('FX_EffectTree_Remove_Template_TT'),
                items: templates.map((name) => item(name, () => act.removeTemplate(name))),
              },
            ]
          : []),
      ],
    },
    text('FX_EffectTree_Save_Template', () => act.saveTemplate(node), {
      tip: t('FX_EffectTree_Save_Template_TT', '.smithbox/Project/FX/Templates'),
      disabled,
    }),
    '-',
    text(node.isHidden ? 'FX_EffectTree_Show' : 'FX_EffectTree_Hide', () =>
      act.show(id, node.isHidden ? 'Show' : 'Hide'),
    ),
    withTip('FX_EffectTree_Solo', () => act.show(id, 'Solo')),
    withTip('FX_EffectTree_Frame', act.frame, { shortcut: 'Frame' }),
    withTip('FX_EffectTree_Edit_Note', () => act.editNote(node)),
    ...(proxy
      ? [
          '-' as const,
          item(t('FX_EffectTree_Open_Proxy', proxy.name), () => act.openEffect(proxy.id), {
            tip: t('FX_EffectTree_Open_Proxy_TT'),
            disabled: !isOther,
          }),
          withTip('FX_EffectTree_Inline_Proxy', () => act.inline(node), {
            disabled: proxy.refusal ? t(`FX_EffectTree_Inline_Refused_${proxy.refusal}`) : !isOther,
          }),
        ]
      : []),
    ...(node.isEditable && !proxy
      ? ['-' as const, withTip('FX_EffectTree_Extract', () => act.extract(node), { disabled: !info.canExtract })]
      : []),
  ]
}

function stateMenu(state: FxTreeItem, info: FxTreeInfo, act: TreeActions, loaded: Loaded): MenuItem[] {
  const id = state.item!
  const isOnly = state.count < 2
  const own = info.isOlder ? 'FX_Dlse_State' : 'FX_EffectTree_State'
  const { clipboard } = loaded
  return [
    {
      label: t('FX_EffectTree_State_Preview'),
      tip: t('FX_EffectTree_State_Preview_TT'),
      checked: state.isPreviewed,
      onselect: () => act.preview(state.index),
    },
    '-',
    ...(info.isOlder
      ? [
          { label: t('FX_Dlse_Action_Add'), tip: t('FX_Dlse_Action_Add_TT'), items: loaded.choices },
          text('FX_Dlse_Paste_Into_State', () => act.edit({ kind: 'pasteAfter', item: id }), {
            shortcut: 'Paste',
            ...(clipboard?.item && clipboard.isStateAction
              ? { tip: t('FX_Dlse_Paste_TT', clipboard.item) }
              : { disabled: t('FX_Dlse_Paste_Empty') }),
          }),
          '-' as const,
          withTip('FX_Dlse_Exit_Add', () => act.edit({ kind: 'addExit', state: id })),
          '-' as const,
        ]
      : []),
    withTip(`${own}_Add`, () => act.edit({ kind: 'addState', near: id })),
    text('FX_EffectTree_State_Duplicate', () => act.edit({ kind: 'duplicate', item: id }), {
      tip: t(`${own}_Duplicate_TT`),
      shortcut: 'Duplicate',
    }),
    text('FX_EffectTree_State_Delete', () => act.deleteState(state), {
      tip: t(`${own}_Delete_TT`),
      shortcut: 'Delete',
      danger: true,
      disabled: isOnly && t('FX_EffectTree_State_Delete_Last_TT'),
    }),
    ...moves(state, act, { tip: t(`${own}_Move_TT`) }),
  ]
}

const exitMenu = (exit: FxTreeItem, info: FxTreeInfo, act: TreeActions): MenuItem[] => [
  withTip('FX_Dlse_Exit_Duplicate', () => act.edit({ kind: 'duplicate', item: exit.item! }), { shortcut: 'Duplicate' }),
  withTip('FX_Dlse_Exit_Delete', () => act.edit({ kind: 'delete', item: exit.item! }), {
    shortcut: 'Delete',
    danger: true,
  }),
  // The older games check their exits all at once
  ...(info.isOlder ? [] : moves(exit, act)),
]

function configMenu(config: FxTreeItem, info: FxTreeInfo, act: TreeActions, { slots }: Loaded): MenuItem[] {
  const id = config.item!
  const states = config.states
  return [
    withTip('FX_EffectTree_Config_Duplicate', () => act.edit({ kind: 'duplicate', item: id }), {
      shortcut: 'Duplicate',
    }),
    withTip('FX_EffectTree_Config_Delete', () => act.edit({ kind: 'delete', item: id }), {
      shortcut: 'Delete',
      danger: true,
      disabled: config.count < 2,
    }),
    states
      ? {
          label: t('FX_EffectTree_Config_Use_For'),
          tip: t('FX_EffectTree_Config_Use_For_TT'),
          items: Array.from({ length: info.states }, (_, state) => ({
            label: t('FX_EffectTree_State', state),
            checked: states.includes(state),
            disabled: states.includes(state),
            onselect: () => act.edit({ kind: 'useConfig', config: id, state }),
          })),
        }
      : { label: t('FX_EffectTree_Config_Use_For'), disabled: t('FX_EffectTree_Config_No_Map_TT') },
    { label: t('FX_EffectTree_Slots'), tip: t('FX_EffectTree_Slots_TT'), items: slots },
  ]
}

/** What the slots of a config can have. Before the scan nobody knows of which types there are examples. */
export function slotItems(config: number, slots: FxSlot[] | null, isScanned: boolean, act: TreeActions): MenuItem[] {
  if (!slots) return [{ heading: t('FX_EffectTree_Slots_None_TT') }]
  return slots.map((slot, index) => {
    const isEmpty = slot.actionType === 0
    const current = slot.choices.find(({ actionType }) => actionType === slot.actionType)
    const name = isEmpty ? t('FX_EffectTree_Slot_Empty') : (current?.name ?? String(slot.actionType))
    const set = (actionType: number | null) => act.edit({ kind: 'setSlot', config, slot: index, actionType })
    return {
      label: `${slot.name}: ${name}`,
      items: [
        ...slot.choices.map((choice) => ({
          label: `${choice.name} (${choice.actionType})`,
          checked: choice === current,
          ...(choice.example === null
            ? { disabled: t(isScanned ? 'FX_EffectTree_Slot_No_Example_TT' : 'FX_EffectTree_Slot_Scanning_TT') }
            : {
                tip: t('FX_EffectTree_Slot_Example_TT', effectName(choice.example), choice.description),
                disabled: choice === current,
              }),
          onselect: () => set(choice.actionType),
        })),
        ...(slot.canBeEmpty
          ? ['-' as const, withTip('FX_EffectTree_Slot_Clear', () => set(null), { disabled: isEmpty })]
          : []),
      ],
    }
  })
}

const effectName = (id: number) => `f${String(id).padStart(9, '0')}`

/** The actions that a state of an older game can get, the commonest first. */
export const actionItems = (state: number, choices: FxActionChoice[] | null, act: TreeActions): MenuItem[] =>
  choices?.length
    ? choices.map(({ actionType, name, uses }) =>
        item(t('FX_Dlse_Action_Template', actionType, name ?? '', uses), () =>
          act.edit({ kind: 'addAction', state, actionType }),
        ),
      )
    : [{ heading: t('FX_Dlse_Templates_None') }]

function actionMenu(action: FxTreeItem, info: FxTreeInfo, act: TreeActions, { clipboard }: Loaded): MenuItem[] {
  const id = action.item!
  if (!info.isOlder)
    return [
      withTip('FX_EffectTree_Action_Copy', () => act.copy(id), { shortcut: 'Copy' }),
      text('FX_EffectTree_Action_Paste', () => act.edit({ kind: 'pasteOver', action: id }), {
        shortcut: 'Paste',
        ...(clipboard?.action
          ? { tip: t('FX_EffectTree_Action_Paste_TT', clipboard.action) }
          : { disabled: t('FX_EffectTree_Action_Paste_Empty') }),
      }),
    ]
  const isCall = action.kind === 'Call'
  const own = isCall ? 'FX_Dlse_Call' : 'FX_Dlse_Action'
  const fixed = action.isFixed && t('FX_Dlse_Call_Fixed_TT')
  const canPaste = clipboard?.item && clipboard.isStateAction !== isCall
  return [
    withTip('FX_Dlse_Copy', () => act.copy(id), { shortcut: 'Copy' }),
    text('FX_Dlse_Paste_After', () => act.edit({ kind: 'pasteAfter', item: id }), {
      shortcut: 'Paste',
      ...(canPaste ? { tip: t('FX_Dlse_Paste_TT', clipboard.item!) } : {}),
      disabled: canPaste ? fixed : t('FX_Dlse_Paste_Empty'),
    }),
    '-',
    withTip(`${own}_Duplicate`, () => act.edit({ kind: 'duplicate', item: id }), {
      shortcut: 'Duplicate',
      disabled: fixed,
    }),
    withTip(`${own}_Delete`, () => act.edit({ kind: 'delete', item: id }), {
      shortcut: 'Delete',
      danger: true,
      disabled: fixed || (isCall && action.count < 2),
    }),
    ...moves(action, act, { tip: t('FX_Dlse_Move_TT'), disabled: fixed }),
  ]
}

export function treeMenu(part: FxTreeItem, info: FxTreeInfo, act: TreeActions, loaded: Loaded): MenuItem[] {
  switch (part.kind) {
    case 'States':
      return [
        withTip(info.isOlder ? 'FX_Dlse_State_Add' : 'FX_EffectTree_State_Add', () =>
          act.edit({ kind: 'addState', near: part.near }),
        ),
      ]
    case 'State':
      return stateMenu(part, info, act, loaded)
    case 'Exit':
      return exitMenu(part, info, act)
    case 'Node':
      return info.isOlder ? [] : nodeMenu(part, info, act, loaded)
    case 'Config':
      return configMenu(part, info, act, loaded)
    case 'Action':
    case 'Call':
      return actionMenu(part, info, act, loaded)
  }
}
