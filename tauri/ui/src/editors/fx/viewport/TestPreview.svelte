<script lang="ts">
  import { useProject } from '$lib/api'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import type { FxPicture } from '../../../bindings/ed-fx/viewport'
  import { mountPlayback } from './playback.svelte'
  import Preview from './Preview.svelte'

  const picture: FxPicture = {
    doc: 123,
    effect: 200,
    nodes: 2,
    shapes: 3,
    state: 1,
    states: 4,
    untyped: 0,
    unmapped: [],
    missing: [],
    previewParams: [],
  }
  useViewport().bind(() => 7)
  mountPlayback(
    useProject(),
    () => 7,
    () => picture,
  )
</script>

<Preview />
