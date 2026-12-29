import { SvelteMap } from 'svelte/reactivity'
import { resource, useProject, type Event, type ProjectApi } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { openTool, report, settingsOf } from '$lib/shell'
import { mountTransport, transportFor } from '$lib/preview/animation.svelte'
import type { BehaviorChoice, BehaviorPicture } from '../../../bindings/ed-havok/viewport'

interface Scene {
  id: number | undefined
  picture: BehaviorPicture | undefined
  refresh(): void
}
// All graph views of a project drive the same character.
const mounted = new SvelteMap<number, Scene>()

export function invalidation(project: number) {
  return (event: Event) => {
    if (event.kind === 'settings-changed') {
      if (
        !event.keys.length ||
        event.keys.some(
          (k) => k.startsWith('GFX_') || k === 'Viewport_Enable_Texturing' || k === 'Viewport_Enable_Model_Masks',
        )
      )
        return 'reload' as const
      return event.keys.some((k) => k.startsWith('BehaviorEditor_Viewport_') || k.startsWith('Viewport_'))
    }
    if (event.kind === 'files-changed' && event.project === project) return 'reload' as const
    if (event.kind === 'doc-changed') return event.project === project
    return event.kind === 'view-changed' && event.project === project && event.editor === 'behavior'
  }
}

export function mount(api: ProjectApi, scene: Scene) {
  mountTransport(
    api,
    () => scene.id,
    () => scene.picture,
  )
  $effect(() => {
    mounted.set(api.id, scene)
    return () => {
      if (mounted.get(api.id) === scene) mounted.delete(api.id)
    }
  })
}

export const switches = [
  ['BehaviorEditor_Viewport_Play_On_Select', 'BHV_Viewer_Play_On_Select', true],
  ['BehaviorEditor_Viewport_Root_Motion', 'BHV_Viewer_Root_Motion', false],
  ['BehaviorEditor_Viewport_Auto_Load_Character', 'BHV_Viewer_Auto_Load', true],
] as const

export function characters(api: ProjectApi) {
  return resource(() => api.call('behavior/viewport/characters', null), {
    outdated: (e) => e.kind === 'files-changed' && e.project === api.id,
  })
}

export function useCharacter() {
  const api = useProject()
  const scene = $derived(mounted.get(api.id))
  const active = $derived(scene?.picture)
  const settings = settingsOf(switches.map(([key]) => key))
  async function choose(choice: BehaviorChoice) {
    const viewport = scene?.id
    if (viewport !== undefined) await api.call('behavior/viewport/choose', { viewport, choice })
  }
  const send = (choice: BehaviorChoice) => void choose(choice).catch(report)
  const frame = () => send({ kind: 'Frame' })
  const unload = () => send({ kind: 'Character', name: null })
  const picker = () => openTool('behavior/characters')
  const wardrobe = () => openTool('behavior/character-preview')
  function menu(): MenuItem[] {
    return [
      {
        label: t('BHV_Viewport_Frame_Character'),
        icon: 'Crosshairs',
        disabled: !active?.loaded,
        tip: t('BHV_Viewer_Frame_TT'),
        onselect: frame,
      },
      {
        label: t('BHV_Viewer_Unload'),
        icon: 'UserTimes',
        disabled: !active?.character,
        tip: t('BHV_Viewer_Unload_TT'),
        onselect: unload,
      },
      { label: t('BHV_Viewer_Character_Selector_Header'), icon: 'Users', onselect: picker },
      { label: t('MODEL_ToolWindow_View_Character_Preview'), icon: 'User', onselect: wardrobe },
      '-',
      ...switches.map(([key, text, fallback]) => ({
        label: t(text),
        tip: t(text + '_TT'),
        checked: settings.values[key] ?? fallback,
        onselect: () => settings.set({ [key]: !(settings.values[key] ?? fallback) }),
      })),
    ]
  }
  return {
    api,
    choose,
    send,
    settings,
    frame,
    unload,
    picker,
    wardrobe,
    menu,
    get picture() {
      return active
    },
    get player() {
      return transportFor(api, scene?.id)
    },
  }
}
export type Viewer = ReturnType<typeof useCharacter>
