<!-- The CSV that a menu or a shortcut asked for. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Dialog, t } from '$lib/kit'
  import type { CsvSource } from '../../../bindings/ed-param/data_transfer'
  import { settingsOf } from '../ui_shell_lists/shared'
  import CsvOutput from './CsvOutput.svelte'
  import Delimiter from './Delimiter.svelte'
  import { Output } from './state.svelte'

  interface Props {
    api: ProjectApi
    source: CsvSource
    /** Of the param. */
    name: string
    /** The only one in it. */
    field?: string
    onclose: () => void
  }

  let { api, source, name, field, onclose }: Props = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  const output = new Output()
  const settings = settingsOf(['Param_Export_Delimiter'])
  $effect(() => {
    if (settings.values.Param_Export_Delimiter === undefined) return
    untrack(() => void output.make(api, name, source))
    return () => output.cancel()
  })
</script>

<Dialog
  bind:open
  title={field === undefined
    ? t('PARAM_MassEdit_Header_CSV_Export')
    : t('PARAM_MassEdit_Header_CSV_Export_Field', field)}
  width={56}
>
  <div class="content">
    <Delimiter />
    <CsvOutput {api} {output} />
  </div>
</Dialog>

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }
</style>
