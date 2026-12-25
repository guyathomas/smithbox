import type { ProjectId } from '$lib/api'

/** How a new actor is made. The numbers are rows of params, and -1 is none. */
export class ActorForm {
  source = $state<'part' | 'dummy' | 'character'>('part')
  part = $state<string>()
  character = $state<string>()
  charaInit = $state(-1)
  npcParam = $state(-1)
  /** What a human wears: 0 the equipment of the player, 2 nothing. */
  equip = $state(0)
  animation = $state<string>()
  loops = $state(true)
  position = $state.raw<[number, number, number]>([0, 0, 0])
  facing = $state(0)
  /** The cut that the position is for. */
  placedFor: number | null = null
  search = $state.raw({ text: '', exact: false })
}

const forms = new Map<string, ActorForm>()

/** Kept while another tool is shown. */
export function formOf(project: ProjectId, view: number): ActorForm {
  const key = `${project}/${view}`
  const form = forms.get(key) ?? new ActorForm()
  forms.set(key, form)
  return form
}
