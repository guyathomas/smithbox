<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="material"
  settings="MaterialEditor"
  hint={t('MAT_Merge_Hint')}
  sourcePrefix="MAT_Merge"
  sources={['Project', 'File', 'Transfer']}
  extensions={['matbin', 'mtd', 'matbinbnd', 'mtdbnd', 'bnd', 'dcx']}
/>
