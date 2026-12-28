<!--
  A viewport with what is around it, as an editor puts it on its page: the bar with the menus, the text over the picture and
  what is being loaded. The editor opens the viewport and gives what is its own. C#: VulkanViewport.OnGui.
-->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { ErrorPanel } from '$lib/kit'
  import { liveSettings, type LiveSettings } from '$lib/settings'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import { ViewportCanvas, type PictureInfo } from '../canvas'
  import type { MouseLook } from '../canvas/mouse-look'
  import { info, liveCamera } from './commands.svelte'
  import LoadPanel from './LoadPanel.svelte'
  import type { EditorMenus } from './menus'
  import Overlay from './Overlay.svelte'
  import ViewportMenu from './ViewportMenu.svelte'

  interface Props {
    viewport: ViewportId
    settings?: LiveSettings
    look?: MouseLook
    menus?: EditorMenus
    /** Buttons in the bar for what the editor shows. */
    quick?: Snippet
    /** Lines of text over the picture, each a `p`. */
    lines?: Snippet
    /** What lies over the picture and fits it, such as labels. It gets the picture that is shown. */
    children?: Snippet<[PictureInfo]>
    /** The viewport was closed, or can't be reached. */
    onended?: () => void
    onvisibility?: (visible: boolean) => void
  }

  const {
    viewport,
    settings = liveSettings(),
    menus,
    quick,
    lines,
    children,
    onended,
    onvisibility,
    look,
  }: Props = $props()
  const camera = liveCamera(() => viewport)
  const about = info(() => viewport)
  let picture = $state.raw<PictureInfo>()
</script>

<div class="viewport">
  {#if about.error}<ErrorPanel error={about.error} compact />{/if}
  {#if about.value}<ViewportMenu info={about.value} {settings} {camera} {menus} {quick} />{/if}
  <div class="picture">
    <!-- The right button turns the camera, however far the mouse goes -->
    <ViewportCanvas
      {viewport}
      frameRate={settings.value?.Viewport_Frame_Rate}
      {onended}
      {onvisibility}
      {look}
      lock={[2]}
      onpicture={(next) => (picture = next)}
    >
      {#if picture}{@render children?.(picture)}{/if}
      <Overlay {viewport} {settings} {camera} {picture}>{@render lines?.()}</Overlay>
    </ViewportCanvas>
  </div>
  <LoadPanel {viewport} />
</div>

<style>
  .viewport {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
  }

  .picture {
    flex: 1;
    min-height: 0;
    container: viewport-image / size;
  }
</style>
