<!-- A component as the Tools panel shows it: with a project around it and nothing else. -->
<script lang="ts">
  import type { Component } from 'svelte'
  import { ProjectScope } from '$lib/api'

  let { shown: Shown, ...rest }: { shown: Component<Record<string, unknown>>; [prop: string]: unknown } = $props()
</script>

<ProjectScope project={1}><Shown {...rest} /></ProjectScope>
