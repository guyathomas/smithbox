<script lang="ts">
  import type { PartProps } from '$lib/props'

  const { data }: PartProps = $props()
</script>

<span>{data}</span>

<style>
  span {
    color: var(--kit-muted);
    font-size: 0.9em;
  }
</style>
