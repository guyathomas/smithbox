<!-- An editor that gives all that it can. -->
<script lang="ts">
  import { Button } from '$lib/kit'
  import type { ViewportId } from '../../../../bindings/sb-render/presenter'
  import { Viewport, type EditorMenus } from '..'

  interface Props {
    viewport: ViewportId
    onmark?: () => void
  }

  const { viewport, onmark }: Props = $props()

  const menus: EditorMenus = {
    first: () => [{ label: 'Play' }],
    filters: () => [{ label: 'Filters', items: [{ label: 'Assets', checked: true }] }],
  }
</script>

<Viewport {viewport} {menus}>
  {#snippet quick()}<Button plain onclick={onmark}>Quick</Button>{/snippet}
  {#snippet lines()}<p>Own line</p>{/snippet}
  {#snippet children(picture)}<div style="position: absolute; right: 0">Picture {picture.number}</div>{/snippet}
</Viewport>
