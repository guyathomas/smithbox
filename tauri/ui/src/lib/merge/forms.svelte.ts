import { onEvent } from '$lib/api'
import { MergeForm } from './state.svelte'
import type { FileMergeEditor } from './types'

const forms = new Map<string, MergeForm>()
let watching = false

/** Tools can be hidden while a task is running. Retain the source and plan for the life of the view. */
export function editorForm(project: number, editor: FileMergeEditor, view: number) {
  if (!watching) {
    watching = true
    onEvent('view-changed', ({ project, editor, view, change }) => {
      if (change === 'Closed') forms.delete(`${project}/${editor}/${view}`)
    })
    onEvent('projects-changed', ({ open }) => {
      for (const key of forms.keys()) {
        if (!open.some(({ id }) => id === Number(key.split('/')[0]))) forms.delete(key)
      }
    })
  }
  const key = `${project}/${editor}/${view}`
  const form = forms.get(key) ?? new MergeForm()
  forms.set(key, form)
  return form
}
