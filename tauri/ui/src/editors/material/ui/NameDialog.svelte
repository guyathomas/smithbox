<!-- The name of a copy or the new name of a material, with what is wrong with it while it is typed. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { NameCheck, NameUse } from '../../../bindings/ed-material/edit'
  import { usedBy } from './used'

  interface Props {
    api: ProjectApi
    view: number
    use: NameUse
    file: number
    /** Of the material now. */
    name: string
    binder: string
    onclose: () => void
  }
  let { api, view, use, file, name: old, binder, onclose }: Props = $props()

  const text = $derived(use === 'Rename' ? 'MAT_FileList_Rename' : 'MAT_FileList_Duplicate')
  const action = $derived(use === 'Rename' ? 'material/file/rename' : 'material/file/duplicate')
  let open = $state(true)
  let name = $state('')
  let checked = $state.raw<NameCheck>()
  let warning = $state('')
  let round = 0

  async function check(next: string) {
    // Leaving the field with a press on the button must not disable that again
    if (round && next === name) return
    const mine = ++round
    name = next
    checked = undefined
    const answer = await api.call('material/file/name-problem', { file, name: next, usage: use })
    if (mine === round) checked = answer
  }
  onMount(() => {
    const suggest = async () => {
      if (use === 'Rename') return check(old)
      const unique = await api.call('material/file/unique-name', { file })
      // Another one can be typed by now
      if (!round) await check(unique)
    }
    void suggest().catch(report)
    if (use === 'Rename') {
      void api
        .call('material/file', { file })
        .then((info) => (warning = usedBy(info.usedBy)))
        .catch(report)
    }
  })
  $effect(() => {
    if (!open) onclose()
  })
  const blocked = $derived(checked?.result ? false : (checked?.problem ?? t(`${text}_Title`)))
</script>

<Dialog
  bind:open
  title={t(`${text}_Title`)}
  apply={t(`MAT_FileList_Action_${use}`)}
  cancel={t('MAT_FileList_Cancel')}
  width={36}
  {blocked}
  onapply={() => api.call(action, { view, file, name })}
>
  <div class="fields" oninput={(event) => void check((event.target as HTMLInputElement).value).catch(report)}>
    <p>{t(`${text}_Hint`, old, binder)}</p>
    <TextField
      value={name}
      label={t('MAT_FileList_Name_Header')}
      error={checked?.problem ?? undefined}
      oncommit={check}
    />
    {#if checked?.result}<p class="muted">{t('MAT_FileList_Name_Result', checked.result)}</p>{/if}
    {#if warning}<p>{warning}</p>{/if}
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
