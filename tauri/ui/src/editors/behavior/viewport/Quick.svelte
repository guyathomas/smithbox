<script lang="ts">
  import { IconButton, t } from '$lib/kit'
  import type { Viewer } from './session.svelte'
  const { viewer }: { viewer: Viewer } = $props()
</script>

<IconButton
  plain
  icon="Crosshairs"
  label={t('BHV_Viewer_Frame')}
  tip={t('BHV_Viewer_Frame_TT')}
  disabled={!viewer.picture?.loaded}
  onclick={viewer.frame}
/>
<IconButton
  plain
  icon="UserTimes"
  label={t('BHV_Viewer_Unload')}
  tip={t('BHV_Viewer_Unload_TT')}
  disabled={!viewer.picture?.character}
  onclick={viewer.unload}
/>
<IconButton plain icon="Users" label={t('BHV_Viewer_Character_Selector_Header')} onclick={viewer.picker} />
<IconButton plain icon="User" label={t('MODEL_ToolWindow_View_Character_Preview')} onclick={viewer.wardrobe} />
