<script lang="ts">
  import { t } from '$lib/kit'
  import EditorMerge from '$lib/merge/EditorMerge.svelte'
</script>

<EditorMerge
  editor="esd"
  settings="EsdEditor"
  hint={t('ESD_Merge_Hint')}
  sourcePrefix="ESD_Merge"
  extensions={['esd', 'talkesdbnd', 'chresdbnd', 'menuesdbnd', 'dcx']}
/>
