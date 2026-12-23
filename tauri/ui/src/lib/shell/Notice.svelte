<!-- What an editor has to say after its menus. One that fails is written down, and the menus stay as they are. -->
<script lang="ts">
  import { ProjectScope, type ProjectId } from '$lib/api'
  import type { Menus } from './define'
  import { crash, report } from './report'

  let { load, project }: { load: NonNullable<Menus['notice']>; project: ProjectId } = $props()

  const component = $derived.by(() => {
    const loading = load()
    loading.catch((error) => report(error, 'notice'))
    return loading
  })
</script>

<svelte:boundary onerror={(error) => void crash(error, 'notice')}>
  {#await component then { default: Content }}
    <div class="notice kit-cut" role="status">
      <ProjectScope {project}><Content /></ProjectScope>
    </div>
  {:catch}
    <!-- Reported above -->
  {/await}
  {#snippet failed()}{/snippet}
</svelte:boundary>

<style>
  .notice {
    /* It has a tooltip, so it is cut before the logs are */
    flex-shrink: 10000;
    align-self: center;
    min-width: 0;
    margin-left: 0.8rem;
  }

  .notice:empty {
    display: none;
  }
</style>
