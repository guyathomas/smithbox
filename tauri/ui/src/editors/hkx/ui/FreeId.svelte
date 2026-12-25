<!-- Gives a clip the next number that no clip of the file has (`HavokPropertyDecorators.cs`). -->
<script lang="ts">
  import { Button, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { run, type FreeId } from './shared.svelte'

  const { data, cell, place, edit }: PartProps = $props()
  const { free } = $derived(data as FreeId)
  const text = $derived(String(free))
</script>

<Button
  tip={free === null ? undefined : t('HAVOK_Properties_Free_ID_TT', free)}
  disabled={free === null ? t('HAVOK_Properties_Free_ID_None') : cell.text[0] === text}
  onclick={() => run(edit([text], place))}
>
  {t('HAVOK_Properties_Free_ID')}
</Button>
