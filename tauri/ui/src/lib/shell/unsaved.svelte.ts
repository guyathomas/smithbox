/**
 * Asks about unsaved changes before the program ends or a project is closed, reloaded or removed, as
 * `UnsavedChangesPrompt.cs`. Rust checks again and refuses when something is unsaved that nobody has agreed to lose.
 */
import { SvelteMap } from 'svelte/reactivity'
import { onDestroy } from 'svelte'
import { ApiError, onEvent, projectApi, startAppTask, type OpenProjectInfo, type ProjectId } from '$lib/api'
import { confirm, finishEdits, t } from '$lib/kit'
import type { ListedProject } from '../../bindings/sb-core/app_host'
import { editorInfo } from './editors'
import { groupBy } from './group'
import { addLine } from './log.svelte'
import { report } from './report'
import { mayAllBeSaved, shell } from './state.svelte'

export type UnsavedAction = 'Exit' | 'Unload' | 'Reload' | 'Remove'

interface Subject {
  name: string
  guid: string
  id: ProjectId | undefined
}

/** Something unsaved that only the page has, such as a form. */
export interface Draft {
  /** The guid of the project it belongs to. */
  guid: string
  project: string
  /** As the prompt lists it, already in the user's language. */
  name: string
  files: string[]
  save: () => Promise<unknown>
  /** The user agreed to lose it, and the project is closed. */
  discard?: () => void
}

const drafts = new Map<symbol, () => Draft[]>()

/** Puts a component's drafts on the list when the program ends or their project is closed, while it is there. */
export function defineDrafts(list: () => Draft[]) {
  const key = Symbol()
  drafts.set(key, list)
  onDestroy(() => drafts.delete(key))
}

export interface UnsavedGroup {
  project: string
  editors: { name: string; files: string[] }[]
}

export type Answer = 'save' | 'discard' | 'cancel'

export const prompt = $state<{
  action?: UnsavedAction
  state: 'asking' | 'saving'
  incomplete: boolean
  project: string
  groups: UnsavedGroup[]
}>({ state: 'asking', incomplete: false, project: '', groups: [] })

let answer: ((answer: Answer) => void) | undefined
export function answerPrompt(with_: Answer) {
  answer?.(with_)
  answer = undefined
}

const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time))

const draftsOf = (action: UnsavedAction, subjects: Subject[]) =>
  action === 'Exit' || action === 'Unload'
    ? [...drafts.values()]
        .flatMap((list) => list())
        .filter((draft) => action === 'Exit' || subjects.some((subject) => subject.guid === draft.guid))
    : []

async function gather(action: UnsavedAction, subjects: Subject[]) {
  const groups = new SvelteMap<string, UnsavedGroup>()
  const group = (guid: string, project: string) => {
    const there = groups.get(guid) ?? { project, editors: [] }
    groups.set(guid, there)
    return there
  }
  let saving = false
  for (const { id, guid, name } of subjects) {
    if (id === undefined) continue
    try {
      const unsaved = await projectApi(id).call('files/unsaved')
      saving ||= unsaved.saving
      const files = groupBy(unsaved.files, (file) => file.editor)
      for (const [editor, list] of files) {
        group(guid, name).editors.push({
          name: t(editorInfo(editor)?.title ?? editor),
          files: list.map((file) => file.name),
        })
      }
    } catch (error) {
      // Closed meanwhile, which leaves nothing to lose
      if (ApiError.from(error).code !== 'NotFound') throw error
    }
  }
  for (const draft of draftsOf(action, subjects)) {
    group(draft.guid, draft.project).editors.push({ name: draft.name, files: draft.files })
  }
  return { groups: [...groups.values()], saving }
}

/** False when the user kept a project from being saved, to look at something first. */
async function saveEverything(action: UnsavedAction, subjects: Subject[]): Promise<boolean> {
  const failed = (name: string) => (error: unknown) =>
    addLine('Error', t('UNSAVED_Save_Failed_Log', name), ApiError.from(error).message)
  for (const draft of draftsOf(action, subjects)) await draft.save().catch(failed(draft.name))
  for (const { id, name } of subjects) {
    if (id === undefined) continue
    const api = projectApi(id)
    if (!(await mayAllBeSaved(api, true))) return false
    await api.startTask('files/save-all').done.catch(failed(name))
  }
  return true
}

/** Undefined: the user keeps everything as it is. */
async function ask(action: UnsavedAction, subjects: Subject[]): Promise<'nothing left' | 'discard' | undefined> {
  // Its edit belongs to what is asked about
  finishEdits()
  let incomplete = false
  try {
    for (;;) {
      const { groups, saving } = await gather(action, subjects)
      if (saving) {
        // A save the user has just made still lists its files
        Object.assign(prompt, { action, state: 'saving' })
        await pause(200)
        continue
      }
      if (!groups.length) return 'nothing left'
      const project = subjects.length === 1 ? subjects[0]!.name : ''
      Object.assign(prompt, { action, state: 'asking', incomplete, project, groups })
      const said = await new Promise<Answer>((resolve) => (answer = resolve))
      if (said === 'cancel') return undefined
      if (said === 'discard') return 'discard'
      prompt.state = 'saving'
      if (!(await saveEverything(action, subjects))) return undefined
      incomplete = true
    }
  } finally {
    prompt.action = undefined
  }
}

let busy = false

/** Asks if anything is unsaved, then runs. False when the user cancelled it, or another question is open. */
async function guarded(
  action: UnsavedAction,
  subjects: Subject[],
  run: (discard: boolean) => Promise<unknown>,
): Promise<boolean> {
  if (busy) return false
  busy = true
  try {
    for (let round = 0; ; round++) {
      const said = await ask(action, subjects)
      if (!said) return false
      const dropped = said === 'discard' ? draftsOf(action, subjects) : []
      try {
        await run(said === 'discard')
        dropped.forEach((draft) => draft.discard?.())
        return true
      } catch (error) {
        // Something was changed between the question and now
        if (ApiError.from(error).code !== 'Refused' || said === 'discard' || round === 2) throw error
      }
    }
  } finally {
    busy = false
  }
}

const subject = ({ id, guid, name }: OpenProjectInfo): Subject => ({ id, guid, name })

export const closeProject = (project: OpenProjectInfo) =>
  guarded(
    'Unload',
    [subject(project)],
    (discard) => startAppTask('project/close', { project: project.id, discard }).done,
  )

/** `before` runs once the user agreed, such as saving the settings that need it. */
export const reloadProject = (project: OpenProjectInfo, before?: () => Promise<unknown>) =>
  guarded('Reload', [subject(project)], async (discard) => {
    await before?.()
    await startAppTask('project/reload', { project: project.id, discard }).done
  })

/** Takes a project off the list. Its files stay. */
export const removeProject = ({ configuration: { guid, name }, open }: ListedProject) =>
  guarded(
    'Remove',
    [{ guid, name, id: open ?? undefined }],
    (discard) => startAppTask('project/remove', { guid, discard }).done,
  )

const exit = (discard: boolean) => startAppTask('app/exit', { discard }).done

export async function exitProgram(): Promise<boolean> {
  try {
    return await guarded('Exit', shell.open.map(subject), exit)
  } catch (reason) {
    const error = ApiError.from(reason)
    if (error.code === 'Cancelled' || busy) return false
    report(reason)
    // A failure must not keep the window open for ever. The C# program then closes without asking
    busy = true
    try {
      const agreed = await confirm({
        title: t('SHELL_Exit'),
        text: t('SHELL_Exit_Failed', error.message),
        accept: t('UNSAVED_Action_Discard_Exit'),
        danger: true,
      })
      if (agreed) await exit(true)
      return agreed
    } finally {
      busy = false
    }
  }
}

export const watchClosing = () => onEvent('close-requested', () => void exitProgram().catch(report))
