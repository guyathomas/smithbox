/** What the pages of the Settings Editor share: the selected project, changing a setting, and lists that a project gives. */
import { ApiError, callApp, projectApi, startAppTask, type ProjectId } from '$lib/api'
import { confirm, t } from '$lib/kit'
import { shell } from '$lib/shell'
import type { Named } from '../../../bindings/ed-project/preferences_ui'
import type { Change, Choice, ChoiceList, Item, Page } from './definitions/define'

/** The short name of the selected project's game: `ER`. */
export const selectedGame = () =>
  shell.projects.find(({ open }) => open !== null && open === shell.selected)?.gameFolder

export const isShown = (page: Page) => !page.editor || shell.stateOf(page.editor)?.kind === 'Loaded'

export const nameOf = (item: Item) => item.name?.() ?? t(item.title)

/** Whether the search finds it. Its heading counts as part of its name. */
export function matches(item: Item, search: string): boolean {
  const wanted = search.trim().toLowerCase()
  if (!wanted) return true
  const texts = [nameOf(item), item.tip ? t(item.tip) : '', item.under ? t(item.under) : '']
  return texts.some((text) => text.toLowerCase().includes(wanted))
}

/** One that isn't in the selected project's game does nothing there. */
export function isOfGame(item: Item, game = selectedGame()): boolean {
  return !item.games || game === undefined || item.games.includes(game)
}

export async function apply(item: Item, change: Change) {
  await callApp('settings/set', { values: change })
  if (item.after && shell.selected !== null) await item.after(shell.selected)
}

export async function listChoices(list: ChoiceList, project: ProjectId): Promise<Choice[]> {
  const named = (all: Named[]) => all.map(({ name, key }) => ({ value: name, text: key }))
  if (list === 'textLanguages') return named(await projectApi(project).startTask('settings/text-languages').done)
  const choices = await projectApi(project).call('settings/param-choices')
  if (list !== 'reloaderVersions') return named(choices[list])
  return choices.reloaderVersions.map((version, at) => ({ value: String(at), text: version }))
}

export async function resetPreferences() {
  const question = { title: t('SETTINGS_Action_Revert_Preferences'), text: t('PREF_Action_Prompt'), danger: true }
  if (await confirm(question)) await startAppTask('settings/reset').done
}

export async function resetShortcuts() {
  const question = {
    title: t('SETTINGS_Action_Revert_Shortcuts'),
    text: t('INPUT_Menu_Revert_All_Confirm'),
    danger: true,
  }
  if (await confirm(question)) await callApp('settings/reset-bindings', null)
}

/** False: there is one of that name, and it stays. */
export async function saveTheme(name: string): Promise<boolean> {
  try {
    await startAppTask('settings/export-theme', { name, overwrite: false }).done
  } catch (error) {
    const { code, message } = ApiError.from(error)
    if (code !== 'Conflict') throw error
    if (!(await confirm({ title: t('SYS_Warning_Header'), text: message, danger: true }))) return false
    await startAppTask('settings/export-theme', { name, overwrite: true }).done
  }
  return true
}
