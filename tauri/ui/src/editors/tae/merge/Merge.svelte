<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="tae"
  settings="TimeActEditor"
  hint={t('TAE_Merge_Hint')}
  sourcePrefix="TAE_Merge"
  extensions={['tae', 'anibnd', 'objbnd', 'geombnd', 'behbnd', 'dcx']}
/>
