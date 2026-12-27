<script lang="ts">
  import type { Component } from 'svelte'
  import { ProjectScope } from '$lib/api'

  const { shown: Shown, ...rest }: { shown: Component<Record<string, unknown>>; [name: string]: unknown } = $props()
</script>

<ProjectScope project={1}>
  <div style="height: 600px; width: 500px"><Shown {...rest} /></div>
</ProjectScope>
