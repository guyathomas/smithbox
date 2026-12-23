<!-- Chooses one of a few. For many, use Combo, which has a filter. -->
<script lang="ts" generics="T = undefined">
  import type { ComponentProps } from 'svelte'
  import Combo from './Combo.svelte'

  let props: Omit<ComponentProps<typeof Combo<T>>, 'filter'> = $props()
</script>

<Combo {...props as ComponentProps<typeof Combo<T>>} filter={false} />
