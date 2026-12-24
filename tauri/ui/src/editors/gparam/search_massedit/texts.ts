/** The keys for what can be chosen. Those of scopes, step fields and operators have a tooltip under the same name with `_TT`. */
import { t } from '$lib/kit'
import type {
  GparamComparison,
  GparamMassEditAction,
  GparamMassEditFound,
  GparamMassEditTarget,
  GparamRowPart,
  GparamScope,
  GparamStepField,
  GparamStepOperator,
} from '../../../bindings/ed-gparam/search_massedit'

export const optionsOf = (names: Record<string, string>) =>
  Object.entries(names).map(([value, key]) => ({ value, label: t(key) }))

export const parts: Record<GparamRowPart, string> = {
  Value: 'GPARAM_SearchTool_Value_Target_Value',
  ID: 'GPARAM_SearchTool_Value_Target_ID',
  TimeOfDay: 'GPARAM_SearchTool_Value_Target_Time_Of_Day',
}

const comparisonNames: Partial<Record<GparamComparison, string>> = {
  Equals: '=',
  NotEquals: '!=',
  Less: '<',
  LessOrEqual: '<=',
  Greater: '>',
  GreaterOrEqual: '>=',
}

const comparisons: Record<GparamComparison, string> = {
  Contains: 'GPARAM_SearchTool_Comparison_Contains',
  Equals: 'GPARAM_SearchTool_Comparison_Equals',
  NotEquals: 'GPARAM_SearchTool_Comparison_Not_Equals',
  Less: 'GPARAM_SearchTool_Comparison_Less',
  LessOrEqual: 'GPARAM_SearchTool_Comparison_Less_Or_Equal',
  Greater: 'GPARAM_SearchTool_Comparison_Greater',
  GreaterOrEqual: 'GPARAM_SearchTool_Comparison_Greater_Or_Equal',
  Between: 'GPARAM_SearchTool_Comparison_Between',
}

export const comparisonOptions = () =>
  (Object.keys(comparisons) as GparamComparison[]).map((value) => ({
    value,
    label: comparisonNames[value] ?? t(comparisons[value]),
  }))
export const comparisonTip = (comparison: GparamComparison) => t(`${comparisons[comparison]}_TT`)

/** The part of a file that a local search can be about. */
export const searchScopes = {
  SelectedFile: 'GPARAM_SearchTool_Scope_File',
  SelectedGroup: 'GPARAM_SearchTool_Scope_Group',
  SelectedField: 'GPARAM_SearchTool_Scope_Field',
} satisfies Partial<Record<GparamScope, string>>
export type SearchScope = keyof typeof searchScopes

/** From the smallest to the largest. */
export const scopes: Record<GparamScope, string> = {
  SelectedValues: 'GPARAM_MassEditTool_Scope_Selected_Values',
  SelectedField: 'GPARAM_MassEditTool_Scope_Selected_Field',
  SelectedGroup: 'GPARAM_MassEditTool_Scope_Selected_Group',
  SelectedFile: 'GPARAM_MassEditTool_Scope_Selected_File',
  AllFiles: 'GPARAM_MassEditTool_Scope_All_Files',
}

export const targets: Record<GparamMassEditTarget, string> = {
  Values: 'GPARAM_MassEditTool_Target_Values',
  Fields: 'GPARAM_MassEditTool_Target_Fields',
  Groups: 'GPARAM_MassEditTool_Target_Groups',
}

export const actions: Record<GparamMassEditAction, string> = {
  Edit: 'GPARAM_MassEditTool_Action_Edit',
  Delete: 'GPARAM_MassEditTool_Action_Delete',
  Duplicate: 'GPARAM_MassEditTool_Action_Duplicate',
}

export const stepFields: Record<GparamStepField, string> = {
  Value: 'GPARAM_MassEditTool_Field_Value',
  Component1: 'GPARAM_MassEditTool_Field_Component_1',
  Component2: 'GPARAM_MassEditTool_Field_Component_2',
  Component3: 'GPARAM_MassEditTool_Field_Component_3',
  Component4: 'GPARAM_MassEditTool_Field_Component_4',
  ID: 'GPARAM_MassEditTool_Field_ID',
  TimeOfDay: 'GPARAM_MassEditTool_Field_Time_Of_Day',
}
/** The four components have one tooltip. */
export const stepFieldTip = (field: GparamStepField) => t(`${stepFields[field].replace(/(Component)_\d$/, '$1')}_TT`)

export const operators: Record<GparamStepOperator, string> = {
  Set: 'GPARAM_MassEditTool_Operator_Set',
  Add: 'GPARAM_MassEditTool_Operator_Add',
  Subtract: 'GPARAM_MassEditTool_Operator_Subtract',
  MultiplyBy: 'GPARAM_MassEditTool_Operator_Multiply',
  DivideBy: 'GPARAM_MassEditTool_Operator_Divide',
  AtLeast: 'GPARAM_MassEditTool_Operator_At_Least',
  AtMost: 'GPARAM_MassEditTool_Operator_At_Most',
  Toggle: 'GPARAM_MassEditTool_Operator_Toggle',
}

/** How much was found, and in how many fields and files. */
export function countOf({ query, matches, fields, files }: GparamMassEditFound): string {
  const text = {
    Values: t('GPARAM_MassEditTool_Matches_Values', matches, fields),
    Fields: t('GPARAM_MassEditTool_Matches_Fields', matches),
    Groups: t('GPARAM_MassEditTool_Matches_Groups', matches),
  }[query.target]
  return query.scope === 'AllFiles' ? `${text} ${t('GPARAM_MassEditTool_Matches_Files', files)}` : text
}
