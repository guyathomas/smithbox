<!-- One component over the editors of a project. One that fails is written down and gone; the editors go on. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { provideProject, type ProjectId } from '$lib/api'
  import { overlays } from './define'
  import { crash, report } from './report'

  let { id, project }: { id: string; project: ProjectId } = $props()

  untrack(() => provideProject(project))
  const component = untrack(() => overlays.get(id)!.load())
  component.catch((error) => report(error, id))
</script>

<svelte:boundary onerror={(error) => void crash(error, id)}>
  {#await component then { default: Content }}
    <Content />
  {:catch}
    <!-- Reported above -->
  {/await}
  {#snippet failed()}{/snippet}
</svelte:boundary>
