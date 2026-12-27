<!-- An object of the map, which a click selects. -->
<script lang="ts">
  import { tooltip } from '$lib/kit'
  import { run, useMaps } from '../ui/shared.svelte'

  let {
    name,
    object,
    tip,
    invalid = false,
  }: { name: string; object: number; tip: string; invalid?: boolean } = $props()

  const { api, view, shared } = useMaps()
</script>

<button
  type="button"
  class={['kit-cut', { invalid }]}
  {@attach tooltip(tip)}
  onclick={() => run(shared.select(api, view.view, object))}
>
  {name}
</button>

<style>
  button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;

    &:hover {
      text-decoration: underline;
    }
  }
</style>
