import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { TimeActGraph, TimeActTrack, TrackChange } from '../../../bindings/ed-tae/ui'
import { onOff, type Switches } from './menus'

export interface GraphActions {
  copy: () => void
  paste: (frame: number) => void
  duplicate: () => void
  remove: () => void
  revert: () => void
  selectAll: () => void
  change: (change: TrackChange) => void
  goToSource: () => void
  fit: () => void
  fitSelection: () => void
}

/** The text for one, or with how many there are. The key of the second has an s at the end. */
export const counted = (key: string, count: number) => (count > 1 ? t(`${key}s`, count) : t(key))

export function eventMenu({ selected, revertible }: TimeActGraph, act: GraphActions): MenuItem[] {
  const text = (what: string) => counted(`TAE_GraphWindow_${what}_Event`, selected.length)
  return [
    { label: text('Copy'), shortcut: keyText('Copy'), onselect: act.copy },
    { label: text('Duplicate'), shortcut: keyText('Duplicate'), onselect: act.duplicate },
    { label: text('Delete'), shortcut: keyText('Delete'), danger: true, onselect: act.remove },
    '-',
    {
      label: counted('TAE_Vanilla_Revert_Event', revertible),
      tip: t('TAE_Vanilla_Revert_Event_TT'),
      disabled: !revertible,
      onselect: act.revert,
    },
    '-',
    { label: t('TAE_GraphWindow_Select_All'), shortcut: keyText('SelectAll'), onselect: act.selectAll },
  ]
}

/** Events of another animation can only be looked at here. */
export function importedMenu({ import: from }: TimeActGraph, act: GraphActions): MenuItem[] {
  if (!from) return []
  if (from.origin === null) return [{ heading: t('TAE_GraphWindow_Imported_Missing', from.name) }]
  return [
    {
      label: t('TAE_GraphWindow_Go_To_Source', from.originName),
      tip: t('TAE_GraphWindow_Go_To_Source_TT', from.originTimeAct),
      onselect: act.goToSource,
    },
  ]
}

export function trackMenu(
  { eventType, name, count, collapsed }: TimeActTrack,
  graph: TimeActGraph,
  act: GraphActions,
): MenuItem[] {
  const isOnly = graph.only === eventType
  return [
    { heading: name },
    {
      label: t('TAE_GraphWindow_Track_Select_All', count),
      disabled: !!graph.import,
      onselect: () => act.change({ kind: 'Select', eventType }),
    },
    '-',
    {
      label: t(collapsed ? 'TAE_GraphWindow_Track_Expand' : 'TAE_GraphWindow_Track_Collapse'),
      tip: t('TAE_GraphWindow_Track_Collapse_TT'),
      onselect: () => act.change({ kind: 'Collapse', eventType, collapsed: !collapsed }),
    },
    {
      label: t('TAE_GraphWindow_Track_Hide'),
      tip: t('TAE_GraphWindow_Track_Hide_TT'),
      onselect: () => act.change({ kind: 'Hide', eventType }),
    },
    {
      label: t(isOnly ? 'TAE_GraphWindow_Track_Unsolo' : 'TAE_GraphWindow_Track_Solo'),
      tip: t('TAE_GraphWindow_Track_Solo_TT'),
      onselect: () => act.change({ kind: 'Only', eventType: isOnly ? null : eventType }),
    },
    ...(isFiltering(graph)
      ? [{ label: t('TAE_GraphWindow_Track_Show_All'), onselect: () => act.change({ kind: 'ShowAll' }) }]
      : []),
  ]
}

export const isFiltering = ({ only, hiddenTypes }: TimeActGraph) => only !== null || hiddenTypes > 0

export const graphCog = (
  graph: TimeActGraph,
  settings: Switches,
  player: { loop: boolean },
  act: GraphActions,
): MenuItem[] => [
  {
    label: t('TAE_GraphWindow_Graph_Menu'),
    items: [
      onOff(settings, 'TimeActEditor_Graph_Display_Event_Names', 'TAE_Editor_Options_Event_Names'),
      onOff(settings, 'TimeActEditor_Graph_Display_Outside_Playback', 'TAE_Editor_Options_Outside_Playback'),
    ],
  },
  {
    label: t('TAE_GraphWindow_Playback_Menu'),
    items: [
      {
        label: t('TAE_GraphWindow_Loop'),
        tip: t('TAE_GraphWindow_Loop_TT'),
        checked: player.loop,
        onselect: () => (player.loop = !player.loop),
      },
    ],
  },
  {
    label: t('TAE_GraphWindow_View_Menu'),
    items: [
      { label: t('TAE_GraphWindow_Zoom_Fit'), tip: t('TAE_GraphWindow_Zoom_Fit_TT'), onselect: act.fit },
      {
        label: t('TAE_GraphWindow_Zoom_Selection'),
        tip: t('TAE_GraphWindow_Zoom_Selection_TT'),
        disabled: !graph.selected.length,
        onselect: act.fitSelection,
      },
      {
        label: t('TAE_GraphWindow_Show_All_Tracks'),
        tip: t('TAE_GraphWindow_Show_All_Types_TT'),
        disabled: !isFiltering(graph),
        onselect: () => act.change({ kind: 'ShowAll' }),
      },
    ],
  },
]
