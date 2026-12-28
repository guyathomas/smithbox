<script lang="ts">
  import Scale from './Scale.svelte'
  let open = $state(true)
</script>

<Scale bind:open source={{ doc: 42, character: 'c1234' }} view={3} />
