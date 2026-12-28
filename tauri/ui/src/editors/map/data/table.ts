import { t } from '$lib/kit'
import type { Event } from '$lib/api'
import { isOf } from '../ui/shared.svelte'

export const caption = (name: string, ...values: unknown[]) => t('MAP_Table_' + name, ...values)
export const changed = (event: Event, project: number, view: number) =>
  isOf(event, project, view) ||
  event.kind === 'settings-changed' ||
  event.kind === 'locale-changed' ||
  (event.kind === 'doc-changed' && event.project === project)
