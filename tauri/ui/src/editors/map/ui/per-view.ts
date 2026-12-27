import { onEvent, type ProjectId } from '$lib/api'

/** What a view of the maps keeps while no panel shows it. It goes with the view, whose number the next one can get. */
export function perView<T>(make: () => T): (project: ProjectId, view: number) => T {
  const all = new Map<string, T>()
  let isWatched = false
  function watch() {
    if (isWatched) return
    isWatched = true
    onEvent('view-changed', ({ project, editor, view, change }) => {
      if (editor === 'map' && change === 'Closed') all.delete(`${project}/${view}`)
    })
    onEvent('projects-changed', ({ open }) => {
      const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
      for (const key of [...all.keys()]) if (!isOpen(key)) all.delete(key)
    })
  }
  return (project, view) => {
    watch()
    const key = `${project}/${view}`
    const known = all.get(key) ?? make()
    all.set(key, known)
    return known
  }
}
