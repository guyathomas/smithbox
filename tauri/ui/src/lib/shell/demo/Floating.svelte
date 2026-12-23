<script lang="ts">
  import { useProject } from '$lib/api'

  const api = useProject()
</script>

<section aria-label="Findings">
  Project {api.id}
  <button type="button">Look</button>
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
