<script lang="ts">
  import { useProject } from '$lib/api'
  import type { BehaviorPicture } from '../../../bindings/ed-havok/viewport'
  import { mount } from './session.svelte'
  import Characters from './Characters.svelte'
  import Animation from './Animation.svelte'

  const api = useProject()
  const picture: BehaviorPicture = {
    docs: [],
    character: 'c2010',
    loaded: true,
    requested: 'a000_003000.hkx',
    missing: false,
    clips: [
      { animation: 'a000_003000.hkx', clip: 'Idle' },
      { animation: 'a000_004000.hkx', clip: 'Heavy attack' },
    ],
    warning: null,
    composite: false,
    outfit: { row: null, female: false, individual: false, parts: [null, null, null, null, null, null] },
    parts: [],
  }
  mount(api, { id: 9, picture, refresh() {} })
</script>

<div class="example">
  <div><Characters /></div>
  <div><Animation /></div>
</div>

<style>
  .example {
    display: grid;
    grid-template-columns: 1fr 1fr;
    height: 100%;
  }
  .example > div {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
</style>
