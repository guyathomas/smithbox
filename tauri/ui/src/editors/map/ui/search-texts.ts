/** What the search of Map Contents says, wherever its conditions are typed. */
import { t } from '$lib/kit'
import type { SearchProblem } from '../../../bindings/ed-map/page'

export function problemText(problem: SearchProblem) {
  if ('Incomplete' in problem) return t('MAP_Contents_Search_Incomplete', problem.Incomplete)
  if ('NoProperty' in problem) return t('MAP_Contents_Search_No_Property', problem.NoProperty)
  return t('MAP_Contents_Search_Not_A_Number', problem.NotANumber.value, problem.NotANumber.comparator)
}

export const searchHelp = () =>
  ['Commands', 'Types', 'Fields', 'Examples'].map((name) => t(`MAP_Contents_Search_Help_${name}`))
