import { tick } from 'svelte'
import { run, type Havok } from './shared.svelte'

interface Where {
  list: { reveal: (row: number) => Promise<unknown> }
  row: number
}

/** Scrolls a list to what a link or an undo has chosen, once for each. Call it while the component is made. */
export function follow({ info, of, shared }: Havok, panel: string, where: () => Where | undefined) {
  const id = `${of.editor}/${panel}/${of.view}`
  $effect(() => {
    const jump = info.value?.jumps ?? 0
    const to = where()
    if (!to || jump === (shared.followed.get(id) ?? 0)) return
    shared.followed.set(id, jump)
    run(tick().then(() => to.list.reveal(to.row)))
  })
}
