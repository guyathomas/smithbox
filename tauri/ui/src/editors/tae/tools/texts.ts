import { t } from '$lib/kit'
import type { Comparison } from '../../../bindings/ed-tae/tae_edit'

const contains = 'TAE_MassEditTool_Comparison_Contains'
const between = 'TAE_MassEditTool_Comparison_Between'
const number = 'TAE_MassEditTool_Comparison_Number_TT'

/** The label, which is a key only for words, and the key of the tooltip. */
const comparisons: Record<Comparison, [label: string, tip: string]> = {
  Contains: [contains, `${contains}_TT`],
  Equals: ['=', 'TAE_MassEditTool_Comparison_Equals_TT'],
  NotEquals: ['!=', 'TAE_MassEditTool_Comparison_Not_Equals_TT'],
  Less: ['<', number],
  LessOrEqual: ['<=', number],
  Greater: ['>', number],
  GreaterOrEqual: ['>=', number],
  Between: [between, `${between}_TT`],
}

const nameOf = (label: string) => (label.length > 2 ? t(label) : label)

export const comparisonOptions = () =>
  Object.entries(comparisons).map(([value, [label, tip]]) => ({ value, label: nameOf(label), tip: t(tip) }))
export const comparisonTip = (comparison: Comparison) => t(comparisons[comparison][1])
