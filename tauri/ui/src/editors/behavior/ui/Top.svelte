<!-- The search over a list of a behavior, which all lists share, and buttons. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import type { MenuItem } from '$lib/kit'
  import type { BehaviorViewInfo } from '../../../bindings/ed-havok/behavior_ui'
  import Header from '../../hkx/ui/Header.svelte'
  import type { Behavior } from './shared.svelte'

  interface Props {
    behavior: Behavior
    info: BehaviorViewInfo
    title: string
    cog?: () => MenuItem[]
    onleave: () => void
    children?: Snippet
  }
  let { behavior, info, title, cog, onleave, children }: Props = $props()
  const { options } = untrack(() => behavior)

  // What something else than a click selected may not be among what was searched for
  let jumps = untrack(() => info.jumps)
  $effect(() => {
    if (info.jumps === jumps) return
    jumps = info.jumps
    if (!untrack(() => options.search.text)) return
    options.search = { text: '', exact: untrack(() => options.search.exact) }
  })
</script>

<Header
  {title}
  start={options.search}
  {...cog ? { cog } : {}}
  onsearch={(text, exact) => (options.search = { text, exact })}
  {onleave}
  {children}
/>
