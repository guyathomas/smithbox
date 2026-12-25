import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import type { SoundPanel } from '../../../bindings/ed-sound/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { copyText, run, type SoundView } from './shared.svelte'

export const settingKeys = [
  'SoundEditor_Play_On_Select',
  'SoundEditor_Bank_List_Display_Aliases',
  'SoundEditor_Bank_List_Truncate_Aliases',
  'SoundEditor_Entry_List_Display_Aliases',
  'SoundEditor_Entry_List_Truncate_Aliases',
  'SoundEditor_Event_List_Display_Aliases',
  'SoundEditor_Event_List_Truncate_Aliases',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
export interface Switches {
  readonly values: Partial<Pick<Settings, Key>>
  set: (values: Partial<Pick<Settings, Key>>) => void
}

const item = (
  label: string,
  tip: string | undefined,
  onselect: () => void,
  disabled: boolean | string = false,
): MenuItem => ({ label, tip: tip && t(tip), onselect, disabled })

const onOff = ({ values, set }: Switches, key: Key, text: string, disabled = false): MenuItem => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked: values[key] ?? false,
  disabled,
  onselect: () => set({ [key]: !values[key] }),
})

export const playOnSelect = (settings: Switches) =>
  onOff(settings, 'SoundEditor_Play_On_Select', 'SOUND_View_Toggle_Play_On_Select')

const aliasToggles = (settings: Switches, list: 'Bank' | 'Entry' | 'Event'): MenuItem[] => {
  const shown = `SoundEditor_${list}_List_Display_Aliases` as const
  return [
    onOff(settings, shown, 'EDITOR_Alias_Display'),
    onOff(settings, `SoundEditor_${list}_List_Truncate_Aliases`, 'EDITOR_Alias_Truncate', !settings.values[shown]),
  ]
}

/** What an entry of a list's options and its button both do. */
export interface Act {
  run: () => void
  disabled: boolean
}

const cogItem = (text: string, tip: string, act: Act) => item(t(text), tip, act.run, act.disabled)

/** The selected bank, which can't be exported while another export runs. */
export function bankActs(sound: SoundView, panel: SoundPanel) {
  const { bank } = panel
  const disabled = !bank || bank.state === 'Failed' || !sound.canExport
  const save = (format: 'Wav' | 'Wem') => () => {
    if (bank) sound.export(bank.name, { kind: 'Bank', bank: bank.id }, format)
  }
  const fold = (open: boolean) => () =>
    run(sound.api.call('sound/view/fold', { view: sound.view.view, row: null, open }))
  return {
    wav: { run: save('Wav'), disabled },
    wem: { run: save('Wem'), disabled: disabled || !bank?.isWwise },
    copyPath: { run: () => bank && copyText(bank.path), disabled: !bank },
    expand: { run: fold(true), disabled: !panel.isFolded },
    collapse: { run: fold(false), disabled: !panel.bankCount },
  } satisfies Record<string, Act>
}

export const bankCog = (acts: ReturnType<typeof bankActs>, isWwise: boolean, settings: Switches): MenuItem[] => [
  cogItem('SOUND_Cog_Export_Bank_Wav', 'SOUND_Export_Bank_All_Wav_TT', acts.wav),
  ...(isWwise ? [cogItem('SOUND_Cog_Export_Bank_Wem', 'SOUND_Cog_Export_Bank_Wem_TT', acts.wem)] : []),
  cogItem('SOUND_Cog_Copy_Bank_Path', 'SOUND_Cog_Copy_Bank_Path_TT', acts.copyPath),
  cogItem('SOUND_Cog_Expand_All', 'SOUND_Cog_Expand_All_TT', acts.expand),
  cogItem('SOUND_Cog_Collapse_All', 'SOUND_Cog_Collapse_All_TT', acts.collapse),
  '-',
  ...aliasToggles(settings, 'Bank'),
]

export function bankMenu(sound: SoundView, row: ListRow | undefined): MenuItem[] {
  if (!row || row.heading) return []
  const [name = '', , , , problem, path = '', isWwise] = row.cells
  const disabled = problem || !sound.canExport
  const save = (format: 'Wav' | 'Wem') => () => sound.export(name, { kind: 'Bank', bank: row.id }, format)
  return [
    item(t('SOUND_Action_Copy_Path_Bank'), undefined, () => copyText(path)),
    '-',
    item(t('SOUND_Export_Bank_All_Wav'), 'SOUND_Export_Bank_All_Wav_TT', save('Wav'), disabled),
    ...(isWwise ? [item(t('SOUND_Export_Bank_All_Wem'), 'SOUND_Cog_Export_Bank_Wem_TT', save('Wem'), disabled)] : []),
  ]
}

/** What the cells of `sound/sounds` hold, as `lists.rs` puts them. */
export function readSound({ cells }: ListRow) {
  const [index, playing, name = '', silent, alias, length, format, source] = cells
  const [replaced, sourceFile, soundId, mediaId, streamPath, canRevert] = cells.slice(8)
  return {
    index,
    playing,
    name,
    silent,
    alias,
    length,
    format,
    source,
    replaced,
    sourceFile,
    soundId,
    mediaId,
    streamPath,
    canRevert,
  }
}

/** What the cells of `sound/events` hold. */
export function readEvent({ cells }: ListRow) {
  const [index, playing, name = '', known, alias, actions, count, note, audible = '0', soundId, eventId] = cells
  return { index, playing, name, known, alias, actions, count, note, audible: Number(audible), soundId, eventId }
}

const isListFiltered = (panel: SoundPanel) => panel.searches.sounds.text.trim() !== ''

/** The list as it is searched: the whole bank without a search. */
export function listedAct(sound: SoundView, panel: SoundPanel, count: number): Act {
  const { bank } = panel
  const save = async () => {
    if (!bank) return
    if (!isListFiltered(panel)) return sound.export(bank.name, { kind: 'Bank', bank: bank.id }, 'Wav')
    const sounds = await sound.api.call('sound/view/listed', { view: sound.view.view })
    sound.export(`${bank.name}_filtered`, { kind: 'Sounds', sounds }, 'Wav')
  }
  return { run: () => run(save()), disabled: !count || !sound.canExport }
}
const listedItem = (panel: SoundPanel, count: number, act: Act) =>
  item(
    t(isListFiltered(panel) ? 'SOUND_Export_Visible_Wav' : 'SOUND_Export_Bank_Wav', count),
    'SOUND_Export_Visible_Wav_TT',
    act.run,
    act.disabled,
  )

/** The selected sound. */
export function soundActs(sound: SoundView, panel: SoundPanel) {
  const id = panel.sound
  const disabled = id === null || panel.toPlay === null
  const save = (format: 'Wav' | 'Wem') => () => {
    if (id !== null) sound.export(panel.bank?.name ?? '', { kind: 'Sound', sound: id }, format)
  }
  return {
    play: { run: () => id !== null && sound.play(id), disabled },
    wav: { run: save('Wav'), disabled: disabled || !sound.canExport },
    wem: { run: save('Wem'), disabled: disabled || !sound.canExport },
  } satisfies Record<string, Act>
}

export const soundCog = (
  panel: SoundPanel,
  acts: ReturnType<typeof soundActs>,
  listed: Act,
  count: number,
  settings: Switches,
): MenuItem[] => [
  cogItem('SOUND_Cog_Play_Sound', 'SOUND_Cog_Play_Sound_TT', acts.play),
  cogItem('SOUND_Cog_Export_Sound_Wav', 'SOUND_Export_Wav_TT', acts.wav),
  ...(panel.bank?.isWwise ? [cogItem('SOUND_Cog_Export_Sound_Wem', 'SOUND_Export_Wem_TT', acts.wem)] : []),
  listedItem(panel, count, listed),
  '-',
  playOnSelect(settings),
  ...aliasToggles(settings, 'Entry'),
]

const copyItem = (text: string, value: string | undefined): MenuItem[] =>
  value ? [item(t(text), undefined, () => copyText(value))] : []

export function soundMenu(
  sound: SoundView,
  panel: SoundPanel,
  row: ListRow | undefined,
  count: number,
  listed: Act,
): MenuItem[] {
  if (!row) return [listedItem(panel, count, listed)]
  const { name, silent, replaced, soundId, mediaId, streamPath, canRevert } = readSound(row)
  const { api, view } = sound
  const cannot = silent || false
  const save = (format: 'Wav' | 'Wem') => () => sound.export(name, { kind: 'Sound', sound: row.id }, format)
  const edit = { history: view.history, sound: row.id }
  const edits: MenuItem[] = [
    ...(replaced ? [item(t('SOUND_Replace_Discard'), undefined, () => run(api.call('sound/discard', edit)))] : []),
    ...(canRevert
      ? [
          item(t('SOUND_Revert_Vanilla'), 'SOUND_Revert_Vanilla_TT', () =>
            run(api.startTask('sound/revert', edit).done),
          ),
        ]
      : []),
  ]
  return [
    item(t('SOUND_Action_Play'), undefined, () => sound.play(row.id), cannot),
    ...copyItem('SOUND_Action_Copy_Name', name),
    ...copyItem('SOUND_Action_Copy_Sound_Id', soundId),
    ...copyItem('SOUND_Action_Copy_Id', mediaId),
    ...copyItem('SOUND_Action_Copy_Path', streamPath),
    ...(edits.length ? ['-' as const, ...edits] : []),
    '-',
    item(t('SOUND_Export_Wav'), 'SOUND_Export_Wav_TT', save('Wav'), cannot || !sound.canExport),
    ...(panel.bank?.isWwise
      ? [item(t('SOUND_Export_Wem'), 'SOUND_Export_Wem_TT', save('Wem'), cannot || !sound.canExport)]
      : []),
    listedItem(panel, count, listed),
  ]
}

/** The selected event. */
export function eventActs(sound: SoundView, panel: SoundPanel) {
  const { event, eventName, eventSounds } = panel
  const disabled = event === null || !eventSounds
  return {
    play: { run: () => event !== null && sound.playEvent(event), disabled },
    wav: {
      run: () => event !== null && sound.export(eventName ?? '', { kind: 'Event', event }, 'Wav'),
      disabled: disabled || !sound.canExport,
    },
    copyName: { run: () => eventName && copyText(eventName), disabled: !eventName },
  } satisfies Record<string, Act>
}

export const eventCog = (acts: ReturnType<typeof eventActs>, playOnly: MenuItem, settings: Switches): MenuItem[] => [
  cogItem('SOUND_Cog_Play_Event', 'SOUND_Cog_Play_Event_TT', acts.play),
  cogItem('SOUND_Cog_Export_Event_Wav', 'SOUND_Export_Event_Wav_TT', acts.wav),
  cogItem('SOUND_Cog_Copy_Event_Name', 'SOUND_Cog_Copy_Event_Name_TT', acts.copyName),
  '-',
  playOnSelect(settings),
  playOnly,
  ...aliasToggles(settings, 'Event'),
]

export function eventMenu(sound: SoundView, row: ListRow | undefined): MenuItem[] {
  if (!row) return []
  const { name, audible, soundId, eventId } = readEvent(row)
  return [
    item(t('SOUND_Action_Play'), undefined, () => sound.playEvent(row.id), !audible),
    ...copyItem('SOUND_Action_Copy_Event_Name', name),
    ...copyItem('SOUND_Action_Copy_Event_Id', eventId),
    ...copyItem('SOUND_Action_Copy_Sound_Id', soundId),
    '-',
    item(
      t('SOUND_Export_Event_Wav', audible),
      'SOUND_Export_Event_Wav_TT',
      () => sound.export(name, { kind: 'Event', event: row.id }, 'Wav'),
      !audible || !sound.canExport,
    ),
  ]
}
