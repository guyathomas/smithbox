<script lang="ts">
  import { EmptyState } from '$lib/kit'
  import AnimationTool from '$lib/preview/AnimationTool.svelte'
  import { l, usePreview } from './preview.svelte'
  const current = usePreview()
</script>

{#if current.active?.picture?.selected == null}
  <EmptyState title={l('AnimationBrowser_No_Face')} />
{:else}
  <AnimationTool />
{/if}
