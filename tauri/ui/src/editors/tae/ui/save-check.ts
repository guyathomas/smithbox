import type { ProjectApi } from '$lib/api'
import { choose, t } from '$lib/kit'

/**
 * Asks what to do with the problems in what a save would write (`TimeActEditorScreen.CheckBeforeSave`). False: it isn't saved.
 * Without a view it is about all sources.
 */
export async function checkBeforeSave(api: ProjectApi, view: number | null): Promise<boolean> {
  const { count, fixable, lines } = await api.call('tae/save-check', { view })
  if (!count) return true

  const answer = await choose({
    title: t('SYS_Warning_Header'),
    text: t('TAE_SaveCheck_Dialog', count, fixable, lines.map((line) => `- ${line}`).join('\n')),
    choices: [
      { id: 'fix', label: t('INTERFACE_Message_Box_Yes') },
      { id: 'save', label: t('INTERFACE_Message_Box_No') },
    ],
  })
  if (answer === 'fix' && fixable) await api.call('tae/save-check/fix', { view })
  return answer !== undefined
}
