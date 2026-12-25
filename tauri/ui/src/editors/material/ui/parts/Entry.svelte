<!-- Puts a param, sampler or texture back as the game has it. The rest of the mark is for the menu. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { EntryMark } from '../rows'
  import { run } from '../shared.svelte'

  const { data, place }: PartProps = $props()
  const api = useProject()
  const mark = $derived(data as EntryMark)

  function revert() {
    const { objects, view } = place.target
    const [file] = objects
    if (view == null || file === undefined) return
    run(api.call('material/entry/revert', { view, file, list: mark.list, index: mark.index }))
  }
</script>

{#if mark.vanilla === 'Modified'}
  <Button tip={t('MAT_Vanilla_Revert_Entry_TT')} onclick={revert}>{t('MAT_Vanilla_Revert_Entry')}</Button>
{/if}
