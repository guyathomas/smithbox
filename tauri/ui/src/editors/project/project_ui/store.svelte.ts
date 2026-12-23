/** What the Project Editor shows: which project, the form for a new one, and settings that aren't applied yet. */
import { SvelteMap } from 'svelte/reactivity'
import { ApiError, callApp, platform, startAppTask } from '$lib/api'
import { confirm, finishEdits, t } from '$lib/kit'
import { closeProject, reloadProject, removeProject, shell, type Draft } from '$lib/shell'
import type { FormCheck, Game, Games, ProjectForm } from '../../../bindings/ed-project/project_ui'
import type { ListedProject, ProjectConfiguration } from '../../../bindings/sb-core/app_host'

/** A new project as far as it is filled in. */
export interface NewForm {
  game: number
  name: string
  projectPath: string
  dataPath: string
  folderTag: string
  editorsOff: string[]
}

const emptyForm = (): NewForm => ({
  game: 0,
  name: '',
  projectPath: '',
  dataPath: '',
  folderTag: '',
  editorsOff: [],
})

export const guidOf = (project: ListedProject) => project.configuration.guid
export const gameName = (folder: string) => t(`PROJECT_Enum_ProjectType_${folder === 'NONE' ? 'Undefined' : folder}`)

/** `ConfigurationEquals`: the order of the editors means nothing. */
function isSame(saved: ProjectConfiguration, draft: ProjectConfiguration): boolean {
  const plain = ({ name, editors, ...rest }: ProjectConfiguration) =>
    JSON.stringify([name.trim(), [...editors].sort(), Object.entries(rest).sort(([a], [b]) => (a < b ? -1 : 1))])
  return plain(saved) === plain(draft)
}

class ProjectEditor {
  /** The guid of the project on the right, which needn't be open. */
  selected = $state<string>()
  creating = $state(false)
  form = $state<NewForm>(emptyForm())
  games = $state.raw<Games>()
  /** Edited settings by guid. They stay while another project is looked at. */
  readonly drafts = new SvelteMap<string, ProjectConfiguration>()
  /** Why the last action on a project failed, by guid. */
  readonly failures = new SvelteMap<string, ApiError>()
  /** Of something that has no project yet. */
  failure = $state.raw<{ title: string; error: ApiError }>()

  get project(): ListedProject | undefined {
    return this.find(this.selected)
  }

  find(guid: string | undefined): ListedProject | undefined {
    return shell.projects.find((project) => guidOf(project) === guid)
  }

  game(folder: string): Game | undefined {
    return this.games?.games.find((game) => game.folder === folder)
  }

  select(guid: string) {
    this.creating = false
    this.failure = undefined
    this.selected = guid
  }

  /** The form keeps what was entered until it is cancelled. */
  showCreate(game?: Game) {
    this.failure = undefined
    this.creating = true
    if (game) this.form = { ...emptyForm(), game: game.game, dataPath: game.installed ?? '' }
  }

  cancelCreate() {
    this.creating = false
    this.failure = undefined
    this.form = emptyForm()
  }

  /** Fills in the data folder, but never over one that the user entered. */
  chooseGame(game: Game | undefined) {
    if (!game) return
    const { dataPath } = this.form
    const filledIn = this.games?.games.some((other) => other.installed === dataPath)
    this.form.game = game.game
    if (!dataPath.trim() || filledIn) this.form.dataPath = game.installed ?? ''
  }

  async create() {
    finishEdits()
    this.failure = undefined
    try {
      const guid = await startAppTask('project/create', $state.snapshot(this.form)).done
      this.form = emptyForm()
      await this.#added(guid)
    } catch (error) {
      this.failure = { title: t('PROJECT_Create_Failed'), error: ApiError.from(error) }
    }
  }

  async import() {
    finishEdits()
    this.failure = undefined
    try {
      const path = await platform.pickFile({
        title: t('PROJECT_Configuration_Action_Select_Project_JSON'),
        filters: [{ name: 'project.json', extensions: ['json'] }],
        place: 'project-import',
      })
      if (path !== null) await this.#added(await startAppTask('project/import', path).done)
    } catch (error) {
      this.failure = { title: t('PROJECT_Import_Failed'), error: ApiError.from(error) }
    }
  }

  async #added(guid: string) {
    // The event may be late
    await shell.refreshProjects()
    this.select(guid)
    // As the C# program: while another one is loading it is only added
    await this.loadOrSwitch(guid)
  }

  /** Does something with a project, and keeps the reason when it fails. */
  async attempt(guid: string, run: () => Promise<unknown>) {
    this.failures.delete(guid)
    try {
      await run()
    } catch (reason) {
      const error = ApiError.from(reason)
      if (error.code !== 'Cancelled') this.failures.set(guid, error)
    }
  }

  async loadOrSwitch(guid: string) {
    if (shell.loading !== null) return
    const open = shell.open.find((open) => open.guid === guid)
    await this.attempt(guid, () => (open ? shell.select(open.id) : startAppTask('project/open', { guid }).done))
  }

  async reload(guid: string) {
    const open = shell.open.find((open) => open.guid === guid)
    if (open && shell.loading === null) await this.attempt(guid, () => reloadProject(open))
  }

  async unload(guid: string) {
    const open = shell.open.find((open) => open.guid === guid)
    if (open) await this.attempt(guid, () => closeProject(open))
  }

  async remove(guid: string) {
    const project = this.find(guid)
    if (!project) return
    const agreed = await confirm({
      title: t('PROJECT_Overview_Remove_Project'),
      text: t('PROJECT_Configuration_Dialog_Delete_Project', project.configuration.name),
      accept: t('PROJECT_Overview_Remove_Project'),
      danger: true,
    })
    // It may have been opened meanwhile
    const now = this.find(guid)
    if (!agreed || !now) return
    await this.attempt(guid, async () => {
      if (await removeProject(now)) this.drafts.delete(guid)
    })
  }

  /** The settings as they are edited. */
  settings(project: ListedProject): ProjectConfiguration {
    return this.drafts.get(guidOf(project)) ?? project.configuration
  }

  edit(guid: string, change: Partial<ProjectConfiguration>) {
    const project = this.find(guid)
    if (!project) return
    const draft = { ...this.settings(project), ...change }
    if (isSame(project.configuration, draft)) this.drafts.delete(guid)
    else this.drafts.set(guid, draft)
  }

  async #save(guid: string) {
    const draft = this.drafts.get(guid)
    if (!draft) return
    await startAppTask('project/save-descriptor', draft).done
    await shell.refreshProjects()
    // What was edited meanwhile stays
    if (this.drafts.get(guid) === draft) this.drafts.delete(guid)
  }

  /** Applies the edited settings. An open project is loaded again with them, after the question about unsaved files. */
  async update(guid: string) {
    finishEdits()
    const open = shell.open.find((open) => open.guid === guid)
    await this.attempt(guid, () => (open ? reloadProject(open, () => this.#save(guid)) : this.#save(guid)))
  }

  /** For the question before the program ends or a project is closed. */
  unsaved(): Draft[] {
    return [...this.drafts.keys()].flatMap((guid) => {
      const project = this.find(guid)
      if (!project) return []
      return {
        guid,
        project: project.configuration.name,
        name: t('UNSAVED_Configuration'),
        files: [t('UNSAVED_Configuration_File')],
        save: () => this.#save(guid),
        discard: () => void this.drafts.delete(guid),
      }
    })
  }
}

export const editor = new ProjectEditor()

export const check = (form: ProjectForm): Promise<FormCheck> => startAppTask('project/check', form).done

/** Explorer copies a path with quotation marks around it. */
export const cleanPath = (path: string) => path.trim().replace(/^"(.*)"$/, '$1')

export type FolderKind = 'project' | 'data'

/** Where the dialog begins: the folder that is entered, else the one in the settings. */
export async function pickFolder(kind: FolderKind, current: string): Promise<string | null> {
  const key = kind === 'data' ? 'Project_Default_Data_Directory' : 'Project_Default_Mod_Directory'
  const folder = current || (await callApp('settings/get', { keys: [key] }))[key]
  return platform.pickFolder({
    title: t(
      kind === 'data'
        ? 'PROJECT_Configuration_Dialog_Select_Game_Directory'
        : 'PROJECT_Configuration_Dialog_Select_Project_Directory',
    ),
    // The place the dialog was left at would come before the folder
    ...(folder ? { folder } : { place: `project-${kind}` }),
  })
}

/** By its name in the C# program's texts, in the order it shows them. */
export const editorSwitches: readonly [id: string, text: string][] = [
  ['map', 'Visual_Map_Editor'],
  ['model', 'Model_Editor'],
  ['tae', 'TimeAct_Editor'],
  ['param', 'Param_Editor'],
  ['text', 'Text_Editor'],
  ['hkx', 'Havok_Editor'],
  ['gparam', 'Gparam_Editor'],
  ['fx', 'Fx_Editor'],
  ['cutscene', 'Cutscene_Editor'],
  ['animation', 'Animation_Editor'],
  ['projectile', 'Projectile_Editor'],
  ['facegen', 'FaceGen_Editor'],
  ['behavior', 'Behavior_Editor'],
  ['emevd', 'Emevd_Editor'],
  ['esd', 'Esd_Editor'],
  ['lua', 'Lua_Editor'],
  ['sound', 'Sound_Editor'],
  ['material', 'Material_Editor'],
  ['texture', 'Texture_Viewer'],
  ['file', 'File_Browser'],
]

export const editorName = (id: string) => {
  const text = editorSwitches.find(([editor]) => editor === id)?.[1]
  return text ? t(`PROJECT_Configuration_Checkbox_${text}`) : id
}
