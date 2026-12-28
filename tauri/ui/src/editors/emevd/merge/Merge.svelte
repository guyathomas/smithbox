<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="emevd"
  settings="EmevdEditor"
  hint={t('EMEVD_Merge_Hint')}
  sourcePrefix="EMEVD_Merge"
  extensions={['emevd', 'dcx']}
/>
