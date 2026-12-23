<!-- The ID of a table group that is made or changed, and the name of one that is there. -->
<script module lang="ts">
  /** A new group has no name yet. */
  export interface Values {
    id: string
    name?: string
  }
</script>

<script lang="ts">
  import { Dialog, NumberField, t, TextField } from '$lib/kit'

  interface Props {
    title: string
    apply?: string
    /** What it begins with. Without them the dialog is closed. */
    values: Values | undefined
    /** Why a group can't get an ID. */
    check: (id: string) => Promise<string | null>
    onclose: () => void
    onapply: (values: Values) => Promise<unknown>
  }

  let { title, apply, values, check, onclose, onapply }: Props = $props()

  let id = $state('')
  let name = $state<string>()
  let problem = $state<string | null>(null)
  $effect.pre(() => {
    if (values) [id, name, problem] = [values.id, values.name, null]
  })
  const isNew = $derived(values?.name === undefined)

  async function commit(text: string) {
    // Free until Rust says otherwise, or a click on Apply that leaves the field would be lost
    ;[id, problem] = [text, null]
    // A group can keep its own
    const answer = !isNew && text === values?.id ? null : await check(text)
    if (text === id) problem = answer
  }

  async function run() {
    await onapply({ id, ...(name !== undefined && { name }) })
    onclose()
  }
</script>

<Dialog
  bind:open={() => !!values, (open) => !open && onclose()}
  {title}
  {apply}
  onapply={run}
  blocked={problem ?? false}
  width={28}
>
  <label>
    <span>{t('PARAM_TableWindow_Col_ID')}</span>
    <NumberField value={id} oncommit={commit} error={problem ?? undefined} />
  </label>
  <p>{t(isNew ? 'PARAM_TableWindow_New_Group_ID_TT' : 'PARAM_TableWindow_Edit_Hint')}</p>
  {#if name !== undefined}
    <label>
      <span>{t('PARAM_TableWindow_Col_Name')}</span>
      <TextField value={name} oncommit={(text) => (name = text)} />
    </label>
  {/if}
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
  }

  p {
    margin: 0.4rem 0;
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
