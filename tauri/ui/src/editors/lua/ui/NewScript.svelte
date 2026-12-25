<!-- A new script that only waits, or a copy of one, and what it adds (`LuaScriptCommands.DrawCreateOrDuplicate`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { resource, type ProjectApi } from '$lib/api'
  import { Dialog, ErrorPanel, Progress, Section, Select, t, TextField } from '$lib/kit'
  import { Job, report } from '$lib/shell'
  import type { NewLuaScriptKind, NewLuaScriptOf } from '../../../bindings/ed-lua/editor'

  interface Props {
    api: ProjectApi
    of: NewLuaScriptOf
    /** The script that is copied. */
    source: string
    /** The binder of the copied script, or that of the map that a new one goes into. */
    binder: string
    onclose: () => void
  }
  let { api, of, source, binder, onclose }: Props = $props()

  let open = $state(true)
  let kind = $state<NewLuaScriptKind>(untrack(() => of.kind))
  let name = $state('NewGoal')
  let id = $state('')
  /** Reads the library and the binders whose goals can be in the way. */
  const reading = new Job()
  const isCopy = $derived(of.copyOf !== null)
  const asked = $derived({ of: { ...of, kind }, id, name })

  /** Unless another one is typed before the answer comes. */
  async function suggest() {
    const before = id
    const suggested = await api.call('lua/new/id', { ...of, kind })
    if (id === before) id = String(suggested)
  }
  onMount(() => {
    void reading
      .run((options) => api.startTask('lua/new/prepare', { ...of, kind }, options))
      .then((failure) => (failure ? undefined : suggest()))
      .catch(report)
    return () => reading.cancel()
  })
  $effect(() => {
    if (!open) onclose()
  })

  const plan = resource(
    () => {
      const args = asked
      return id ? api.call('lua/new/plan', args) : Promise.resolve(undefined)
    },
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const hint = $derived(
    isCopy
      ? t('LUA_Struct_Duplicate_Hint', source, binder)
      : of.into !== null
        ? t('LUA_Struct_New_Into_Hint', binder)
        : t('LUA_Struct_New_Hint'),
  )
  // Behind what is typed until the answer comes: then Rust refuses it when it is applied
  const refusal = $derived(plan.value?.refusal ?? undefined)
</script>

<Dialog
  bind:open
  title={t(isCopy ? 'LUA_Struct_Duplicate_Title' : 'LUA_Struct_New_Title')}
  apply={t(isCopy ? 'LUA_Struct_Duplicate_Button' : 'LUA_Struct_Create_Button')}
  blocked={plan.value ? (refusal ?? false) : t('LUA_Struct_Bad_Id')}
  onapply={() => api.call('lua/new/apply', $state.snapshot(asked))}
>
  <div class="fields">
    <p>{hint}</p>
    {#if !isCopy}
      <Section title={t('LUA_Struct_Kind_Header')} tip={t('LUA_Struct_Kind_Header_TT')}>
        <Select
          value={kind}
          options={[
            { value: 'Battle', label: t('LUA_FileList_Kind_Battle') },
            { value: 'Logic', label: t('LUA_FileList_Kind_Logic') },
          ]}
          onselect={(next) => ((kind = next as NewLuaScriptKind), suggest())}
          label={t('LUA_Struct_Kind_Header')}
        />
      </Section>
      <Section title={t('LUA_Struct_Name_Header')} tip={t('LUA_Struct_Name_Header_TT')}>
        <div oninput={(event) => void (name = (event.target as HTMLInputElement).value)}>
          <TextField value={name} label={t('LUA_Struct_Name_Header')} oncommit={(text) => void (name = text)} />
        </div>
      </Section>
    {/if}
    <Section title={t('LUA_Struct_Id_Header')} tip={t('LUA_Struct_Id_Header_TT')}>
      <div oninput={(event) => void (id = (event.target as HTMLInputElement).value)}>
        <TextField value={id} label={t('LUA_Struct_Id_Header')} oncommit={(text) => void (id = text)} />
      </div>
    </Section>
    {#if reading.running}
      <Progress value={reading.info?.progress ?? null} label={t('LUA_Struct_Reading_Common')} />
    {:else if reading.error ?? plan.error}
      <ErrorPanel error={reading.error ?? plan.error} compact />
    {:else if refusal}
      <p class="problem" role="alert">{refusal}</p>
    {:else if plan.value}
      <p class="muted">{t('LUA_Struct_Will_Add')}</p>
      <ul>
        {#each plan.value.adds as line, index (index)}<li>{line}</li>{/each}
      </ul>
      {#if plan.value.withoutGoal}<p class="warning">{t('LUA_Struct_No_Goal_Found')}</p>{/if}
    {/if}
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    /* Room for what most scripts add, so that the box doesn't jump while the ID is typed */
    min-height: 19rem;
  }

  p,
  ul {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    padding-left: 1.2rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
