import { SvelteMap } from 'svelte/reactivity'
import { onEvent, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { navigate, openTool } from '$lib/shell'
import type {
  Hit,
  MassScope,
  MapQuery as Query,
  MapQueryCategory as QueryCategory,
  MapComparison as Comparison,
  MapStepOperator as Operator,
  MapCondition as Condition,
} from '../../../bindings/ed-maptools/query'
import type { useMaps } from '../../map/ui/shared.svelte'

export const blankCondition = (): Condition => ({ field: '', comparison: 'Contains', value: '', value2: '' })
export const blank = (): Query => ({
  map: '',
  type: '',
  name: '',
  category: 'All',
  ...blankCondition(),
  exact: false,
  ignoreDummies: false,
})
export const searchText = (name: string, ...args: (number | string)[]) => t('MAP_SearchTool_' + name, ...args)
export const massText = (name: string, ...args: (number | string)[]) => t('MAP_MassEditTool_' + name, ...args)

export const scopes: MassScope[] = ['SelectedObjects', 'SelectedMap', 'LoadedMaps', 'AllMaps']
export const categories: QueryCategory[] = ['All', 'Parts', 'Regions', 'Events']
export const comparisons: Comparison[] = [
  'Contains',
  'Equals',
  'NotEquals',
  'Less',
  'LessOrEqual',
  'Greater',
  'GreaterOrEqual',
  'Between',
]
export const comparisonLabel = (c: Comparison) =>
  ({
    Contains: searchText('Comparison_Contains'),
    Equals: '=',
    NotEquals: '≠',
    Less: '<',
    LessOrEqual: '≤',
    Greater: '>',
    GreaterOrEqual: '≥',
    Between: searchText('Comparison_Between'),
  })[c]
export function scopeLabel(scope: MassScope) {
  return {
    SelectedObjects: massText('Scope_Selected_Objects'),
    SelectedMap: searchText('Scope_Selected_Map'),
    LoadedMaps: searchText('Scope_Loaded_Maps'),
    AllMaps: massText('Scope_All_Maps'),
  }[scope]
}
export function operatorLabel(op: Operator) {
  const names: Partial<Record<Operator, string>> = {
    MultiplyBy: 'Multiply',
    DivideBy: 'Divide',
    AtMost: 'At_Most',
    AtLeast: 'At_Least',
    SetRandom: 'Set_Random',
    AddRandom: 'Add_Random',
  }
  return massText('Operator_' + (names[op] ?? op))
}
export function selectHit({ api, view, shared }: ReturnType<typeof useMaps>, hit: Hit) {
  if (hit.object !== null) return shared.select(api, view.view, hit.object)
  return navigate(['map', 'select', hit.map, hit.name, hit.category].join('/'), api.id)
}

export interface Request {
  query: Query
  scope: MassScope
}
export const localRequests = new SvelteMap<ProjectId, Request>()
export const massRequests = new SvelteMap<ProjectId, Request>()
export function sendSearch(project: ProjectId, field: string, value: string) {
  localRequests.set(project, {
    query: { ...blank(), field, value, comparison: 'Equals', exact: true },
    scope: 'LoadedMaps',
  })
  openTool('map/local-search')
}
export function sendMass(project: ProjectId, query: Query, scope: MassScope) {
  massRequests.set(project, { query: { ...query }, scope })
  openTool('map/mass-preview')
}
onEvent('projects-changed', ({ open }) => {
  for (const requests of [localRequests, massRequests]) {
    for (const key of requests.keys()) if (!open.some((p) => p.id === key)) requests.delete(key)
  }
})
