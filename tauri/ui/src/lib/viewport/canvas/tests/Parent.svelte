<!-- Takes the viewport from an object that it replaces, as after a query was loaded again. -->
<script lang="ts">
  import { ViewportCanvas } from '..'

  const { info }: { info: { viewport: number; title: string } } = $props()
</script>

<h1>{info.title}</h1>
<div style="width: 200px; height: 100px"><ViewportCanvas viewport={info.viewport} /></div>
