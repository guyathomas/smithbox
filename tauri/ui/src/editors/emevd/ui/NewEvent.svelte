<!-- An empty event at an ID that is free (`EmevdEventCommands.NewModal`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Dialog, Section, Select, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AddEmevdEvent } from '../../../bindings/ed-emevd/emevd_core'
  import EventId from './EventId.svelte'
  import { restName, RESTS } from './format'

  interface Props {
    api: ProjectApi
    view: number
    file: number
    name: string
    after: number | null
    onclose: () => void
  }

  let { api, view, file, name, after, onclose }: Props = $props()

  let open = $state(true)
  let text = $state<string>()
  let id = $state<number>()
  let rest = $state<AddEmevdEvent['rest']>('Default')

  onMount(() => {
    const asked = untrack(() => ({ file, after }))
    api.call('emevd/event/suggest-id', asked).then(
      ({ id }) => (text = String(id)),
      (error) => (report(error), onclose()),
    )
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

{#if text !== undefined}
  <Dialog
    bind:open
    title={t('EMEVD_Event_New')}
    apply={t('EMEVD_Event_Create')}
    blocked={id === undefined && t('EMEVD_Event_Id_Invalid')}
    onapply={() => api.call('emevd/event/add', { view, file, after, id: id ?? null, rest })}
  >
    <p>{t('EMEVD_Event_New_Hint', name)}</p>
    <EventId {api} {file} event={null} bind:text bind:id />
    <Section title={t('EMEVD_Properties_Event_Rest')} tip={t('EMEVD_Edit_Rest_TT')}>
      <Select
        value={rest}
        options={RESTS.map((value) => ({ value, label: restName(value) }))}
        onselect={(value) => (rest = value as AddEmevdEvent['rest'])}
        label={t('EMEVD_Properties_Event_Rest')}
      />
    </Section>
  </Dialog>
{/if}
