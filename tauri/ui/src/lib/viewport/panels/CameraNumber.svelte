<!-- A number of the camera of one viewport. The key with `_TT` explains it. -->
<script lang="ts">
  import { RangeField, t, type Range } from '$lib/kit'
  import type { CameraState, CameraValue } from '../../../bindings/sb-render/viewport_ui'
  import type { LiveCamera } from './commands.svelte'
  import Row from './Row.svelte'

  interface Props {
    camera: LiveCamera
    state: CameraState
    value: CameraValue
    /** The key of what it is called. */
    text: string
    range: Range
    disabled?: boolean
  }

  let { camera, state, value, text, range, disabled }: Props = $props()
</script>

<Row label={t(text)} tip={t(`${text}_TT`)}>
  <RangeField
    value={state[value]}
    {range}
    label={t(text)}
    {disabled}
    live
    bare
    onchange={(to) => camera.change({ kind: 'value', value, to })}
  />
</Row>
