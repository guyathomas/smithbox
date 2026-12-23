<!-- One component over the editors, for the shown project. One that fails is written down and starts
     anew once, then it is gone until another project is shown. The editors go on. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { ProjectScope, type ProjectId } from '$lib/api'
  import { overlays } from './define'
  import { crash, report } from './report'

  let { id, project }: { id: string; project: ProjectId | null } = $props()

  const component = $derived.by(() => {
    const loading = overlays.get(id)!.load()
    loading.catch((error) => report(error, id))
    return loading
  })

  /** The project it has started anew for after a failure, which it does once. A second one is a mistake that stays. */
  let retried: ProjectId | null = null
  let again: (() => void) | undefined
  $effect(() => {
    void project
    again?.()
    again = undefined
  })

  function crashed(error: unknown, reset: () => void) {
    void crash(error, id)
    if (retried === project) again = reset
    else {
      retried = project
      void tick().then(reset)
    }
  }
</script>

<!-- Around the project, so that it also catches what goes wrong when one is left -->
<svelte:boundary onerror={crashed}>
  {#key project}
    {#if project !== null}
      <ProjectScope {project}>
        {#await component then { default: Content }}
          <Content />
        {:catch}
          <!-- Reported above -->
        {/await}
      </ProjectScope>
    {/if}
  {/key}
  {#snippet failed()}{/snippet}
</svelte:boundary>
