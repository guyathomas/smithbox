<!-- A grid beside a list that selects on pointer down. -->
<script lang="ts">
  import { ProjectScope, type PropertyRow, type Target } from '$lib/api'
  import type { MenuItem } from '$lib/kit'
  import { PropertyGrid } from '..'

  interface Props {
    target?: Target | null
    onnavigate?: (command: string) => void
    onclose?: () => void
    frozen?: (row: PropertyRow) => boolean
    menu?: (row: PropertyRow) => MenuItem[]
    background?: boolean
  }

  let { target = { source: 'test/object', objects: [1] }, ...rest }: Props = $props()

  let shown = $derived(target)
  export const select = (...objects: number[]) => (shown = { source: 'test/object', objects })

  let grid = $state<ReturnType<typeof PropertyGrid>>()
  export const reveal = (path: string) => grid?.reveal(path)
</script>

<button onpointerdown={() => select(2)}>Second</button>
<ProjectScope project={1}>
  <div style="display: flex; flex-direction: column; width: 700px; height: 400px">
    <PropertyGrid bind:this={grid} target={shown} history={{ editor: 'test', view: 0 }} label="Fields" {...rest} />
  </div>
</ProjectScope>
