<!-- The field for the ID of an event, with why it can't be that one. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { NumberField, Section, t } from '$lib/kit'
  import { wholeOf } from './format'

  interface Props {
    api: ProjectApi
    file: number
    /** The one that gets the ID, or null for a new one. */
    event: number | null
    text: string
    /** Undefined as long as it can't be used. */
    id: number | undefined
  }

  let { api, file, event, text = $bindable(), id = $bindable() }: Props = $props()

  let problem = $state<string>()
  let round = 0

  /** Asked while typing, so that Apply is ready when the field is left. */
  async function check(typed: string) {
    // Leaving the field with a press on Apply must not disable that again
    if (round && typed === text) return
    const mine = ++round
    text = typed
    id = undefined
    const whole = wholeOf(typed)
    const found =
      whole === undefined || whole < 0 || whole > 0xffffffff
        ? t('EMEVD_Event_Id_Invalid')
        : await api.call('emevd/event/check-id', { file, event, id: whole })
    if (mine !== round) return
    problem = found ?? undefined
    id = found === null ? whole : undefined
  }
  onMount(() => void check(text))
</script>

<Section title={t('EMEVD_Event_Id_Header')} tip={t('EMEVD_Event_Id_Header_TT')}>
  <div oninput={(event) => void check((event.target as HTMLInputElement).value)}>
    <NumberField value={text} oncommit={check} error={problem} label={t('EMEVD_Event_Id_Header')} />
  </div>
</Section>
