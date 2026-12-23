<script lang="ts">
  import { onDestroy } from 'svelte'
  import { useProject } from '$lib/api'

  const api = useProject()
  let broken = $state<'drawing' | 'leaving'>()
  onDestroy(() => {
    if (broken === 'leaving') throw new Error('An overlay that fails when it goes')
  })

  function draw() {
    if (broken === 'drawing') throw new Error('An overlay that fails')
    return `Project ${api.id}`
  }
</script>

<section aria-label="Findings">
  {draw()}
  <button type="button">Look</button>
  <button type="button" onclick={() => (broken = 'drawing')}>Break it</button>
  <button type="button" onclick={() => (broken = 'leaving')}>Break it later</button>
  <input aria-label="Search" />
</section>

<style>
  section {
    position: absolute;
    right: 1rem;
    bottom: 1rem;
    width: 12rem;
    height: 6rem;
    background: var(--ImGui_ChildBg);
  }
</style>
