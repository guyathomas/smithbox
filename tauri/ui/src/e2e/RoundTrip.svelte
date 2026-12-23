<!-- Uses one command of each kind in headless/src/demo.rs. A component test runs it against the mock, Playwright against
     Rust. -->
<script lang="ts">
  import { callApp, ProjectScope, startAppTask, type ProjectId } from '$lib/api'
  import NumberPanel from './NumberPanel.svelte'

  let projects = $state<ProjectId[]>([])
  let opened = $state<number>()

  callApp('test/opened').then((count) => (opened = count))

  async function open(value: number) {
    projects.push(await startAppTask('test/open', value).done)
    opened = await callApp('test/count-opened')
  }
</script>

<button onclick={() => open(5)}>Open</button>
<output aria-label="Opened">{opened}</output>

{#each projects as project (project)}
  <ProjectScope {project}>
    <NumberPanel />
  </ProjectScope>
{/each}
