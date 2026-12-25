import { t } from '$lib/kit'
import type { FindScope, FormField, FoundState, Operator, Placement } from '../../../../bindings/ed-tae/tae_edit'
import type { Action } from './state.svelte'

const tool = (rest: string) => `TAE_MassEditTool_${rest}`

export const scopes: Record<FindScope, string> = {
  SelectedEvents: tool('Scope_Selected_Events'),
  CurrentAnimation: tool('Scope_Current_Animation'),
  CurrentTimeAct: tool('Scope_Current_TimeAct'),
  CurrentSource: tool('Scope_Current_Source'),
  AllSources: tool('Scope_All_Sources'),
}
export const targets = { Events: tool('Target_Events'), Animations: tool('Target_Animations') }
export const actions: Record<Action, string> = {
  Edit: tool('Action_Edit'),
  Delete: tool('Action_Delete'),
  Create: tool('Action_Create'),
}
export const createKinds = { Events: tool('Create_Kind_Events'), Copies: tool('Create_Kind_Copies') }
export const placements: Record<Placement, string> = {
  InEachAnimation: tool('Placement_Each_Animation'),
  AlongsideEachEvent: tool('Placement_Each_Event'),
}
export const operators: Record<Operator, string> = {
  Set: tool('Operator_Set'),
  Add: tool('Operator_Add'),
  Subtract: tool('Operator_Subtract'),
  MultiplyBy: tool('Operator_Multiply'),
  DivideBy: tool('Operator_Divide'),
  AtLeast: tool('Operator_At_Least'),
  AtMost: tool('Operator_At_Most'),
  ResetToDefault: tool('Operator_Reset'),
  Toggle: tool('Operator_Toggle'),
  Shift: tool('Operator_Shift'),
  Scale: tool('Operator_Scale'),
  SetLength: tool('Operator_Set_Length'),
}

export const optionsOf = (texts: Record<string, string>) =>
  Object.entries(texts).map(([value, key]) => ({ value, label: t(key) }))

/** The name of a field, with the internal one if that is another. */
export const fieldLabel = ({ name, label, valueType }: FormField) =>
  label === name || valueType === null ? label : `${label}  (${name})`

/** How many matches there are, and in what. */
export function countOf({ isAboutEvents, count, animations, sources, scope }: FoundState): string {
  const text = isAboutEvents
    ? t('TAE_MassEditTool_Matches_Events', count, animations)
    : t('TAE_MassEditTool_Matches_Animations', count)
  return scope === 'AllSources' ? `${text} ${t('TAE_MassEditTool_Matches_Sources', sources)}` : text
}
