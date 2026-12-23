/** The keys for what can be chosen in the structured mass edit. Each has a tooltip under the same name with `_TT`. */
import type { MassEditComparison, MassEditOperator, MassEditScope } from '../../../bindings/ed-param/ui_mass_edit'

export const scopes: Record<MassEditScope, string> = {
  SelectedRows: 'PARAM_StructuredMassEdit_Scope_Selected_Rows',
  ActiveParam: 'PARAM_StructuredMassEdit_Scope_Active_Param',
  ChosenParams: 'PARAM_StructuredMassEdit_Scope_Chosen_Params',
  AllParams: 'PARAM_StructuredMassEdit_Scope_All_Params',
}

export const comparisons: Record<MassEditComparison, string> = {
  Equals: 'PARAM_StructuredMassEdit_Comparison_Equals',
  NotEquals: 'PARAM_StructuredMassEdit_Comparison_Not_Equals',
  Contains: 'PARAM_StructuredMassEdit_Comparison_Contains',
  AtLeast: 'PARAM_StructuredMassEdit_Comparison_At_Least',
  AtMost: 'PARAM_StructuredMassEdit_Comparison_At_Most',
  Between: 'PARAM_StructuredMassEdit_Comparison_Between',
}

export const operators: Record<MassEditOperator, string> = {
  Set: 'PARAM_StructuredMassEdit_Operator_Set',
  Add: 'PARAM_StructuredMassEdit_Operator_Add',
  Subtract: 'PARAM_StructuredMassEdit_Operator_Subtract',
  MultiplyBy: 'PARAM_StructuredMassEdit_Operator_Multiply',
  DivideBy: 'PARAM_StructuredMassEdit_Operator_Divide',
  AtLeast: 'PARAM_StructuredMassEdit_Operator_At_Least',
  AtMost: 'PARAM_StructuredMassEdit_Operator_At_Most',
  Round: 'PARAM_StructuredMassEdit_Operator_Round',
  SetRandom: 'PARAM_StructuredMassEdit_Operator_Set_Random',
  SetRandomInteger: 'PARAM_StructuredMassEdit_Operator_Set_Random_Integer',
  CopyField: 'PARAM_StructuredMassEdit_Operator_Copy_Field',
  Prefix: 'PARAM_StructuredMassEdit_Operator_Prefix',
  Suffix: 'PARAM_StructuredMassEdit_Operator_Suffix',
  Replace: 'PARAM_StructuredMassEdit_Operator_Replace',
}

/** What each of its fields for a value is about, and their tooltip. The source of `CopyField` is chosen instead. */
export function valuesOf(operator: MassEditOperator): { hints: string[]; tip: string } {
  const of = (tip: string, ...hints: string[]) => ({
    hints: hints.map((hint) => `PARAM_StructuredMassEdit_${hint}_Hint`),
    tip: `PARAM_StructuredMassEdit_${tip}_TT`,
  })
  switch (operator) {
    case 'Replace':
      return of('Step_Replace', 'Step_Find', 'Step_Replace')
    case 'SetRandom':
    case 'SetRandomInteger':
      return of('Step_Random', 'Value_Low', 'Value_High')
    case 'MultiplyBy':
    case 'DivideBy':
      return of('Step_Value', 'Step_Factor')
    case 'Round':
      return of('Step_Value', 'Step_Digits')
    case 'Prefix':
    case 'Suffix':
      return of('Step_Value', 'Step_Text')
    default:
      return of('Step_Value', 'Step_Value')
  }
}
