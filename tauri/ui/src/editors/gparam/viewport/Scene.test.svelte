<script lang="ts">
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import { mount } from './session.svelte'
  import Preview from './Preview.svelte'

  const id = 12
  useViewport().bind(() => id)
  mount({
    id,
    picture: {
      file: 'm11_00_0000',
      fileMap: 'm11_00_00_00',
      map: null,
      count: 0,
      supported: true,
      lit: true,
      docs: [],
      hours: 6.5,
    },
  })
</script>

<div style:--kit-row="1.5rem"><Preview /></div>
