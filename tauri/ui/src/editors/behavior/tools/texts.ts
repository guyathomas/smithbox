/** The texts of the choices of Mass Edit's steps, which are those of the maps' Mass Edit. */
import { t } from '$lib/kit'
import type { BehaviorStepOperator } from '../../../bindings/ed-havok/behavior_tools'

const OPERATORS: Record<BehaviorStepOperator, string> = {
  Set: 'Set',
  Add: 'Add',
  Subtract: 'Subtract',
  MultiplyBy: 'Multiply',
  DivideBy: 'Divide',
  AtLeast: 'At_Least',
  AtMost: 'At_Most',
  SetRandom: 'Set_Random',
  AddRandom: 'Add_Random',
  Toggle: 'Toggle',
  Prefix: 'Prefix',
  Suffix: 'Suffix',
  Replace: 'Replace',
}

export const operatorTip = (operator: BehaviorStepOperator) => t(`MAP_MassEditTool_Operator_${OPERATORS[operator]}_TT`)

export const operatorOptions = (operators: readonly BehaviorStepOperator[]) =>
  operators.map((operator) => ({
    value: operator,
    label: t(`MAP_MassEditTool_Operator_${OPERATORS[operator]}`),
    tip: operatorTip(operator),
  }))
