<script lang="ts">
  import { useProject } from '$lib/api'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import type { FacePicture } from '../../../bindings/ed-facegen/viewport'
  import { mountPreview } from './preview.svelte'
  import Filters from './Filters.svelte'
  import CharacterPreview from './CharacterPreview.svelte'

  const shown: FacePicture = {
    selected: 31,
    female: false,
    docs: [6, 7],
    loaded: 1,
    morphs: 1,
    texture: false,
    warnings: [],
    parts: [{ name: 'fg_a_0100', alias: 'Face' }],
    choices: { row: null, individual: true, female: false, parts: [null, null, null, null, null, null] },
  }
  useViewport().bind(() => 41)
  mountPreview(
    useProject(),
    () => 41,
    () => shown,
  )
</script>

<Filters />
<CharacterPreview />
