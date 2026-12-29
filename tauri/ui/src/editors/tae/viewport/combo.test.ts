import { SvelteMap } from 'svelte/reactivity'
import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ComboPage, TaeStatus } from '../../../bindings/ed-tae/viewport'
import Panel from '../ui/Panel.test.svelte'
import ComboBuilder from './ComboBuilder.svelte'

const status = new SvelteMap<
  number,
  Pick<TaeStatus, 'combo' | 'comboCut' | 'animation' | 'playing' | 'pending' | 'disabled'>
>()
vi.mock('./transport.svelte', () => ({
  useTransport: () => ({
    get active() {
      return { status: status.get(2) }
    },
  }),
}))

test('the current cut follows the loaded clip even when the row has no normal cancel window', async () => {
  setTexts({
    TAE_ComboBuilder_Status_Loading: 'Loading step {0}',
    TAE_ComboBuilder_Status_Cut: 'Active cut at {0}',
    TAE_ComboBuilder_Status_Cut_Early: 'Active cut at {0}, {1} frames sooner',
  })
  const plan: ComboPage = {
    id: { view: 2, source: 7, revision: 1 },
    selected: 14,
    steps: [
      {
        animation: 14,
        name: 'a000_003000',
        alias: '',
        start: 30,
        end: -1,
        cancel: 7,
        cut: { normal: null, early: 30 },
        choices: [[7, 'Attack']],
      },
    ],
    early: true,
    looping: false,
    target: null,
  }
  mockBackend({
    'tae/view/panels': () => ({
      scanned: 1,
      toScan: 1,
      hasBehaviors: false,
      hasAssets: true,
      canSaveDeflate: true,
      source: plan.id.source,
      sourceName: 'c3000',
      kind: 'Character',
      isWaiting: false,
      timeAct: 21,
      timeActName: 'a000',
      isReadable: true,
      nameMask: 'aXXX',
      warning: null,
      animation: plan.selected,
      animationName: 'a000_003000',
      whyNotRegister: null,
      copied: null,
      docs: [7],
      version: 1,
    }),
    'tae/combo/page': () => plan,
  })
  const playing = { combo: 0, playing: true, pending: false, disabled: [], animation: 14 }
  status.set(2, { ...playing, comboCut: { frame: 15, earlier: 105 } })
  await render(Panel, { of: ComboBuilder, view: 2 })
  await expect.element(page.getByText('Active cut at 15, 105 frames sooner')).toBeInTheDocument()
  status.set(2, { ...playing, playing: false, pending: true, comboCut: { frame: 25, earlier: null } })
  await expect.element(page.getByText('Loading step 1')).toBeInTheDocument()
  await expect.element(page.getByText('Active cut at')).not.toBeInTheDocument()
  status.set(2, { ...playing, comboCut: { frame: 25, earlier: null } })
  await expect.element(page.getByText('Active cut at 25')).toBeInTheDocument()
})
