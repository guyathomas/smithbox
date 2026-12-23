import { getContext, setContext } from 'svelte'
import type { ProjectApi } from './index'

const PROJECT = Symbol('project')

export const setScope = (api: ProjectApi) => setContext(PROJECT, api)
export const getScope = () => getContext<ProjectApi | undefined>(PROJECT)
