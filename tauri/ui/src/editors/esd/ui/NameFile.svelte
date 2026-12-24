<!-- The name of a new, copied or renamed file (the box of `EsdFileList.cs`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { CheckedEsdName, EsdNameFor, SuggestedEsdName } from '../../../bindings/ed-esd/ui'

  interface Props {
    api: ProjectApi
    view: number
    of: EsdNameFor
    onclose: () => void
  }

  let { api, view, of, onclose }: Props = $props()

  let open = $state(true)
  let about = $state.raw<SuggestedEsdName>()
  let name = $state('')
  let first = $state('')
  /** What Rust says of the names that are written, or undefined while it is asked. */
  let checked = $state.raw<CheckedEsdName>()
  let round = 0

  /** Asked while typing, so that Apply is ready when the field is left. */
  async function check(change: { name?: string; first?: string }) {
    const next = { name, first, ...change }
    // Leaving the field with a press on Apply must not disable that again
    if (round && next.name === name && next.first === first) return
    const mine = ++round
    ;({ name, first } = next)
    checked = undefined
    const answer = await api.call('esd/name/check', { of, name, first: of.kind === 'NewBinder' ? first : null })
    if (mine === round) checked = answer
  }
  onMount(() => {
    api
      .call('esd/name/suggest', { of: untrack(() => of) })
      .then((suggested) => {
        about = suggested
        return check({ name: suggested.name, first: suggested.first ?? '' })
      })
      .catch((error) => (report(error), onclose()))
  })
  $effect(() => {
    if (!open) onclose()
  })

  const isRename = $derived(of.kind === 'RenameFile')
  const isCopy = $derived(of.kind === 'DuplicateFile' || of.kind === 'DuplicateContainer')
  const isFile = $derived(of.kind === 'DuplicateFile' || of.kind === 'RenameFile')
  const words = $derived.by(() => {
    if (!about) return undefined
    const { source, binder, isTalk } = about
    const header = {
      DuplicateFile: () => t('ESD_File_Duplicate_Header', source, binder),
      RenameFile: () => t('ESD_File_Rename_Header', source, binder),
      NewFile: () => t('ESD_File_New_Esd_Header', binder),
      DuplicateContainer: () => t('ESD_File_Duplicate_Container_Header', source),
      NewBinder: () => t('ESD_File_New_Binder_Header', source),
    }[of.kind]()
    const hint =
      isTalk && of.kind === 'DuplicateFile'
        ? t('ESD_File_Duplicate_Talk_Hint')
        : isTalk && !isFile && of.kind !== 'NewFile'
          ? t('ESD_File_Duplicate_Binder_Hint')
          : undefined
    return { header, hint }
  })
  const title = $derived(
    t(
      {
        DuplicateFile: 'ESD_File_Duplicate',
        RenameFile: 'ESD_File_Rename',
        NewFile: 'ESD_File_New_Esd',
        DuplicateContainer: 'ESD_File_Duplicate_Binder',
        NewBinder: 'ESD_File_New_Binder',
      }[of.kind],
    ),
  )
  const refusal = $derived(checked?.refusal ?? checked?.firstRefusal)
</script>

{#if about && words}
  <Dialog
    bind:open
    {title}
    apply={t(isRename ? 'ESD_File_Rename' : isCopy ? 'ESD_File_Duplicate_Button' : 'ESD_File_Create')}
    blocked={checked ? (refusal ?? false) : t('ESD_File_Name_Invalid')}
    onapply={() =>
      api.startTask('esd/name/use', { view, of, name, first: of.kind === 'NewBinder' ? first : null }).done}
  >
    <div class="fields">
      <p>{words.header}</p>
      <div oninput={(event) => void check({ name: (event.target as HTMLInputElement).value })}>
        <TextField
          value={name}
          label={words.header}
          error={checked?.refusal ?? undefined}
          oncommit={(name) => check({ name })}
        />
      </div>
      {#if of.kind === 'NewBinder'}
        <p>{t('ESD_File_New_Binder_First')}</p>
        <div oninput={(event) => void check({ first: (event.target as HTMLInputElement).value })}>
          <TextField
            value={first}
            label={t('ESD_File_New_Binder_First')}
            error={checked?.firstRefusal ?? undefined}
            oncommit={(first) => check({ first })}
          />
        </div>
      {/if}
      {#if checked?.warning}<p class="warning">{checked.warning}</p>{/if}
      {#if words.hint}<p class="hint">{words.hint}</p>{/if}
    </div>
  </Dialog>
{/if}

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .hint {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
