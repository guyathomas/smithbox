<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="gparam"
  settings="GparamEditor"
  hint={t('GPARAM_Merge_Hint')}
  sourcePrefix="GPARAM_Merge"
  sources={['Project', 'Folder', 'File', 'Transfer']}
  extensions={['gparam', 'gparambnd', 'fltparam', 'dcx']}
/>
