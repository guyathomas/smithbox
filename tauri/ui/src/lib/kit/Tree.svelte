<!-- A VirtualList whose rows have levels: Rust gives them in order with `depth` and `open`. Right opens a branch or goes into
     it, Left closes it or goes to the branch around it. -->
<script lang="ts">
  import type { ComponentProps } from 'svelte'
  import VirtualList from './VirtualList.svelte'

  let props: Omit<ComponentProps<typeof VirtualList>, 'tree'> = $props()
  let list: VirtualList

  export const focus = () => list.focus()
  export const reveal = (id: number) => list.reveal(id)
  export const refresh = () => list.refresh()
</script>

<VirtualList {...props} tree bind:this={list} />
