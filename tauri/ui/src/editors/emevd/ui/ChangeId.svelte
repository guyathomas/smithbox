<!-- Another ID for an event, and for the calls in its file that start it (`EmevdEventCommands.ChangeIdModal`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Checkbox, Dialog, Section, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import EventId from './EventId.svelte'

  interface Props {
    api: ProjectApi
    view: number
    file: number
    name: string
    event: number
    onclose: () => void
  }

  let { api, view, file, name, event, onclose }: Props = $props()

  interface Known {
    /** The one it has. */
    id: number
    calls: number
    common: boolean
  }
  let open = $state(true)
  let known = $state.raw<Known>()
  let text = $state('')
  let id = $state<number>()
  let updates = $state(true)

  async function read(event: number, file: number) {
    const [{ id }, calls, { info }] = await Promise.all([
      api.call('emevd/event/details', { event }),
      api.call('emevd/event/calls', { event }),
      api.call('emevd/file', { file }),
    ])
    text = String(id)
    known = { id, calls, common: info.common }
  }
  onMount(() => {
    untrack(() => read(event, file)).catch((error) => (report(error), onclose()))
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

{#if known}
  <Dialog
    bind:open
    title={t('EMEVD_Event_Change_Id')}
    apply={t('EMEVD_Event_Apply')}
    blocked={id === undefined ? t('EMEVD_Event_Id_Invalid') : id === known.id && t('EMEVD_Event_Id_Same')}
    onapply={() => api.call('emevd/event/set-id', { view, event, id: id!, updateCalls: updates })}
  >
    <p>{t('EMEVD_Event_Change_Id_Hint', known.id, name)}</p>
    <EventId {api} {file} {event} bind:text bind:id />
    <Section title={t('EMEVD_Event_Calls_Header')} tip={t('EMEVD_Event_Calls_Header_TT')}>
      <Checkbox checked={updates} onchange={(on) => void (updates = on)} tip={t('EMEVD_Event_Update_Calls_TT')}>
        {t('EMEVD_Event_Update_Calls', known.calls)}
      </Checkbox>
      {#if known.common}<p class="warning">{t('EMEVD_Event_Change_Id_Common')}</p>{/if}
    </Section>
  </Dialog>
{/if}

<style>
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
