/** What can be done to the objects, events and variables of a behavior: by a menu, a button or a shortcut. */
import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { report } from '$lib/shell'
import type {
  BehaviorAction,
  BehaviorActions,
  BehaviorContents,
  BehaviorForm,
  BehaviorSelected,
} from '../../../bindings/ed-havok/behavior_ui'
import { item } from '../../hkx/ui/menus'
import { copyText, doSelected, run, withSelected, type Behavior } from './shared.svelte'

/** What the menu of an object depends on. */
export type ObjectKind = 'Selector' | 'StateMachine' | 'Clip' | 'State' | 'Modifier' | 'Other'

/** By the word that the outline has beside an object. */
const KINDS: Record<string, ObjectKind> = { CMSG: 'Selector', SM: 'StateMachine', Clip: 'Clip', State: 'State' }
export const kindOf = ({ cells }: ListRow): ObjectKind => (cells[4] ? 'Modifier' : (KINDS[cells[1] ?? ''] ?? 'Other'))

/** Those that can be copied, pasted, duplicated and deleted, with the names that the texts have for them. */
const COPIED = { Selector: 'Selector', StateMachine: 'State_Machine', Clip: 'Clip' } as const
type Copied = keyof typeof COPIED
const isCopied = (kind: ObjectKind): kind is Copied => kind in COPIED

const LISTS: Partial<Record<BehaviorContents, ObjectKind>> = {
  Animations: 'Selector',
  Selectors: 'Selector',
  StateMachines: 'StateMachine',
  Clips: 'Clip',
  Modifiers: 'Modifier',
}

type Asked = (selected: BehaviorSelected) => BehaviorForm | null
const first = ({ object, picked }: BehaviorSelected) => object ?? picked[0] ?? null
/** For the object, event or variable that is selected. */
const one =
  (make: (picked: number) => BehaviorForm): Asked =>
  (selected) => {
    const picked = first(selected)
    return picked === null ? null : make(picked)
  }

export type Actions = ReturnType<typeof actionsOf>

export function actionsOf({ api, of, options, info }: Behavior) {
  const open = (form: BehaviorForm) => void (options.form = form)
  const ask = (make: Asked) =>
    withSelected({ api, of }, (selected) => {
      const form = make(selected)
      if (form) open(form)
    })
  async function act(action: BehaviorAction) {
    const failure = await options.edits.run((more) => api.startTask('behavior/do', { ...of, action }, more))
    if (failure) report(failure)
  }
  const actOn = (make: (object: number) => BehaviorAction) =>
    withSelected({ api, of }, (selected) => {
      const object = first(selected)
      return object === null ? undefined : act(make(object))
    })

  function copy() {
    const done = doSelected({ api, of }, ({ contents, names, picked }) =>
      contents === 'Events' ? copyText(names.join('\n')) : api.call('behavior/copy', { ...of, objects: picked }),
    )
    options.copying = done.catch(() => undefined)
    run(done)
  }
  async function paste(target: number | null) {
    const task = api.startTask('behavior/paste', { ...of, target })
    if ((await task.done) === 'Asks') open({ kind: 'Paste', target })
  }

  const remove: Record<'Events' | 'Variables' | 'Modifiers' | 'Others', () => void> = {
    Events: () => ask(({ picked }) => (picked.length ? { kind: 'DeleteEvents', events: picked } : null)),
    Variables: () => ask(one((variable) => ({ kind: 'DeleteVariable', variable }))),
    Modifiers: () => actOn((object) => ({ kind: 'DeleteModifier', object })),
    Others: () => ask(({ picked }) => (picked.length ? { kind: 'Delete', objects: picked } : null)),
  }
  const duplicate: Record<'Variables' | 'Modifiers' | 'Others', () => void> = {
    Variables: () => ask(one((variable) => ({ kind: 'DuplicateVariable', variable }))),
    Modifiers: () => actOn((object) => ({ kind: 'DuplicateModifier', object })),
    Others: () => ask(one((object) => ({ kind: 'Duplicate', object }))),
  }

  /** For the shortcuts. False when the list has nothing of the kind. */
  function byKey(what: 'copy' | 'paste' | 'duplicate' | 'remove') {
    const contents = info.value?.contents
    if (!contents || contents === 'Objects' || options.form) return false
    const isLast = what === 'copy' || what === 'paste'
    const kind = contents === 'Events' || contents === 'Variables' || contents === 'Modifiers' ? contents : 'Others'
    if (kind === 'Events' ? what === 'paste' || what === 'duplicate' : kind === 'Modifiers' && isLast) return false
    if (what === 'copy') copy()
    else if (what === 'remove') remove[kind]()
    else if (what === 'duplicate') duplicate[kind as 'Variables' | 'Modifiers' | 'Others']()
    else run(pasteHere())
    return
  }
  const pasteHere = async () => {
    await options.copying
    // Also when nothing is selected
    const selected = await api.call('behavior/view/selected', of)
    await paste(selected?.contents === 'Variables' ? null : selected && first(selected))
  }

  const clipboard = (count: number, tip: string): MenuItem[] => [
    item('HAVOK_BehaviorActions_Copy', copy, {
      ...(count > 1 ? { label: t('HAVOK_BehaviorActions_Copy_Selected', count) } : {}),
      tip: t(tip),
      shortcut: 'Copy',
    }),
    item('HAVOK_BehaviorActions_Paste', () => run(pasteHere()), {
      tip: t('HAVOK_BehaviorActions_Paste_TT'),
      shortcut: 'Paste',
    }),
  ]

  function forCopied(kind: Copied, count: number): MenuItem[] {
    const [name, tip] = [COPIED[kind], kind === 'Clip' ? 'Clip' : 'Generator']
    return [
      ...(kind === 'Selector' ? [newAction] : []),
      item(`HAVOK_BehaviorActions_Duplicate_${name}`, duplicate.Others, {
        tip: t(`HAVOK_BehaviorActions_Duplicate_${tip}_TT`),
        shortcut: 'Duplicate',
      }),
      item(`HAVOK_BehaviorActions_Delete_${name}`, remove.Others, {
        ...(count > 1 ? { label: t('HAVOK_BehaviorActions_Delete_Selected', count) } : {}),
        tip: t(`HAVOK_BehaviorActions_Delete_${tip}_TT`),
        shortcut: 'Delete',
        danger: true,
      }),
      ...clipboard(count, 'HAVOK_BehaviorActions_Copy_TT'),
    ]
  }
  const newAction = item('HAVOK_NewAction_Menu', () => ask(one((object) => ({ kind: 'NewAction', object }))), {
    tip: t('HAVOK_NewAction_Menu_TT'),
  })
  const transition = (key: string, field: 'machine' | 'from') =>
    item(
      key,
      () => ask(one((object) => ({ kind: 'AddTransition', machine: null, from: null, to: null, [field]: object }))),
      { tip: t('HAVOK_BehaviorActions_Add_Transition_TT') },
    )

  /** Those of a node only. */
  function forNode(kind: ObjectKind): MenuItem[] {
    if (kind === 'Selector') {
      const add = () => ask(one((selector) => ({ kind: 'AddAnimation', selector })))
      return [item('HAVOK_BehaviorActions_Add_Animation', add, { tip: t('HAVOK_BehaviorActions_Add_Animation_TT') })]
    }
    if (kind === 'State') {
      const clone = () => ask(one((state) => ({ kind: 'CloneState', state })))
      return [
        item('HAVOK_BehaviorActions_Clone_State', clone, { tip: t('HAVOK_BehaviorActions_Clone_State_TT') }),
        newAction,
        transition('HAVOK_BehaviorActions_Add_Transition_From_State', 'from'),
      ]
    }
    return kind === 'StateMachine' ? [transition('HAVOK_BehaviorActions_Add_Transition', 'machine')] : []
  }

  /** `loaded` is undefined until it is known. */
  function forBindings(loaded: Loaded | undefined): MenuItem[] {
    const bindings = loaded?.actions.bindings ?? []
    const removed = bindings.map(({ object: binding, label }): MenuItem => ({
      label,
      onselect: () => void act({ kind: 'RemoveBinding', object: loaded!.object, binding }),
    }))
    return [
      item('HAVOK_BehaviorActions_Bind_Variable', () => ask(one((object) => ({ kind: 'BindVariable', object }))), {
        tip: t('HAVOK_BehaviorActions_Bind_Variable_TT'),
      }),
      {
        label: t('HAVOK_BehaviorActions_Remove_Binding'),
        tip: t('HAVOK_BehaviorActions_Remove_Binding_TT'),
        disabled: !removed.length,
        items: removed,
      },
    ]
  }

  function forModifier(isOff: boolean, loaded: Loaded | undefined): MenuItem[] {
    const added = loaded?.actions.modifiers ?? []
    return [
      item(
        isOff ? 'HAVOK_Modifiers_Enable' : 'HAVOK_Modifiers_Disable',
        () => actOn((object) => ({ kind: 'EnableModifier', object, enabled: isOff })),
        { tip: t('HAVOK_Modifiers_Enable_TT') },
      ),
      item('HAVOK_Modifiers_Duplicate', duplicate.Modifiers, {
        tip: t('HAVOK_Modifiers_Duplicate_TT'),
        shortcut: 'Duplicate',
      }),
      item('HAVOK_Modifiers_Delete', remove.Modifiers, {
        tip: t('HAVOK_Modifiers_Delete_TT'),
        shortcut: 'Delete',
        danger: true,
      }),
      ...(added.length
        ? [
            {
              label: t('HAVOK_Modifiers_Add'),
              items: added.map((template): MenuItem => ({
                label: template.class,
                tip: t('HAVOK_Modifiers_Add_TT', template.name),
                onselect: () => void act({ kind: 'AddModifier', list: loaded!.object, template: template.object }),
              })),
            },
          ]
        : []),
    ]
  }

  /** Only what a bookmark can lead to has the item. */
  function forBookmark(loaded: Loaded | undefined): MenuItem[] {
    if (!loaded || loaded.isBookmarked === null) return []
    const { object, isBookmarked } = loaded
    const toggle = async () => {
      const failure = await options.edits.run((more) =>
        api.startTask('behavior/bookmark/toggle', { ...of, object }, more),
      )
      if (failure) report(failure)
    }
    return [
      '-',
      item(isBookmarked ? 'HAVOK_Bookmarks_Remove' : 'HAVOK_Bookmarks_Add', () => void toggle(), {
        tip: t('HAVOK_Bookmarks_Add_TT'),
      }),
    ]
  }

  interface Loaded {
    object: number
    /** Null when it can't be one. */
    isBookmarked: boolean | null
    count: number
    actions: BehaviorActions
  }

  /** Shown at once, and again when it is known how many are selected and what they are bound to. */
  function forSelected(make: (loaded: Loaded | undefined) => MenuItem[]): MenuItem[] {
    const items = $state<MenuItem[]>(make(undefined))
    withSelected({ api, of }, async (selected) => {
      const object = first(selected)
      if (object === null) return
      const [actions, isBookmarked] = await Promise.all([
        api.call('behavior/actions', { ...of, object }),
        api.call('behavior/bookmark', { ...of, object }),
      ])
      items.splice(0, items.length, ...make({ object, isBookmarked, count: selected.picked.length, actions }))
    })
    return items
  }

  return {
    ask,
    open,
    act,
    copy,
    byKey,
    remove,
    duplicate,
    /** Of a row of the outline. `rest` comes last. */
    node: (row: ListRow, rest: MenuItem[]) => {
      const kind = kindOf(row)
      return forSelected((loaded) => [
        ...(kind === 'Modifier'
          ? forModifier(!!row.cells[5], loaded)
          : [
              ...forNode(kind),
              ...(isCopied(kind) ? forCopied(kind, 1) : []),
              ...(loaded && !loaded.actions.isBindable ? [] : forBindings(loaded)),
            ]),
        ...forBookmark(loaded),
        ...rest,
      ])
    },
    /** Of what is selected in a list of objects. */
    listed: (contents: BehaviorContents, isOff: boolean, rest: MenuItem[]) => {
      const kind = LISTS[contents]
      return forSelected((loaded) => [
        ...(kind === 'Modifier'
          ? forModifier(isOff, loaded)
          : [
              ...(kind && isCopied(kind) ? forCopied(kind, loaded?.count ?? 1) : []),
              ...(kind === 'Clip' ? ['-' as const, ...forBindings(loaded)] : []),
            ]),
        ...forBookmark(loaded),
        ...rest,
      ])
    },
    variable: (): MenuItem[] => [
      item('HAVOK_BehaviorActions_Duplicate_Variable', duplicate.Variables, {
        tip: t('HAVOK_BehaviorActions_Duplicate_Variable_TT'),
        shortcut: 'Duplicate',
      }),
      item('HAVOK_BehaviorActions_Delete_Variable', remove.Variables, {
        tip: t('HAVOK_BehaviorActions_Delete_Variable_TT'),
        shortcut: 'Delete',
        danger: true,
      }),
      ...clipboard(1, 'HAVOK_BehaviorActions_Copy_Variable_TT'),
    ],
  }
}
