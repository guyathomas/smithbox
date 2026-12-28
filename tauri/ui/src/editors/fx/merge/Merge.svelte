<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="fx"
  settings="FxEditor"
  hint={t('FX_Merge_Hint')}
  sourcePrefix="FX_Merge"
  sources={['Project', 'Folder', 'File', 'Transfer']}
  extensions={['ffxbnd', 'dcx']}
/>
