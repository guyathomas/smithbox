<!-- A tooltip for anything. On a single element `{@attach tooltip(text)}` does the same without a wrapper. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip, type TooltipOptions } from './tooltip'

  let { children, ...options }: TooltipOptions & { children: Snippet } = $props()
</script>

<span {@attach tooltip(options)}>{@render children()}</span>
