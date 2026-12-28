<script lang="ts">
  import { useProject } from '$lib/api'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import type { ProjectilePicture } from '../../../bindings/ed-projectile/viewport'
  import { mount } from './player.svelte'
  import Playback from './Playback.svelte'

  const picture: ProjectilePicture = {
    simulation: 5,
    effectsAvailable: true,
    effects: 7,
    missing: ['4001'],
    previewParams: [],
  }
  useViewport().bind(() => 42)
  mount(
    useProject(),
    () => 42,
    () => picture,
  )
</script>

<Playback />
