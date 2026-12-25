<!-- "Register in Behavior" of the Time Act Editor: the clips that animations of a time act need
     (`HavokBehaviorActionsView_Register.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import { Checkbox, Dialog, EmptyState, ErrorPanel, Select, t, tooltip, VirtualList } from '$lib/kit'
  import type { Behavior } from './shared.svelte'
  import { run } from './shared.svelte'

  let { behavior }: { behavior: Behavior } = $props()
  const { api, havok, of, options } = untrack(() => behavior)

  let isAll = $state(false)
  let registered = $state(false)
  let noSelector = $state(false)
  const shown = resource(() => api.call('behavior/registration/info', { ...of, all: isAll }), {
    outdated: (event) => havok.isMine(event) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const info = $derived(shown.value)

  const close = () => run(api.call('behavior/registration/close', of))
  async function apply() {
    const failure = await options.edits.run((more) =>
      api.startTask('behavior/registration/apply', { ...of, all: isAll }, more),
    )
    if (failure) throw failure
  }
  const include = (row: number, included: boolean) =>
    api.call('behavior/registration/include', { ...of, row, included })
  const columns = ['Animation', 'Status', 'Selectors'] as const
</script>

{#snippet animation({ id, cells }: ListRow)}
  {const [name = '', isMissing, status = '', short, long, included] = $derived(cells)}
  <span class="cells">
    <span>
      {#if included}
        <Checkbox checked={included === '1'} label={name} onchange={(checked) => include(id, checked)} />
      {/if}
    </span>
    <span class="kit-cut">
      {name}
      {#if isMissing}
        <span
          class="Not_Admitted"
          {@attach tooltip({ text: t('HAVOK_Register_No_Animation_File_TT', name), wide: true })}
        >
          !
        </span>
      {/if}
    </span>
    {#if status}
      <span
        class={['kit-cut', status]}
        {@attach tooltip({ text: t(`HAVOK_Register_Status_${status}_TT`), wide: true })}
      >
        {t(`HAVOK_Register_Status_${status}`)}
      </span>
    {/if}
    <span
      class="kit-cut"
      {@attach tooltip(long ? { text: `${t('HAVOK_Register_Selectors_TT')}\n${long}`, wide: true } : undefined)}
    >
      {short || '-'}
    </span>
  </span>
{/snippet}

<Dialog
  open
  title={t('HAVOK_Register_Title')}
  apply={t('HAVOK_BehaviorActions_Apply')}
  blocked={!info?.clips && t('HAVOK_Register_Nothing')}
  width={56}
  onapply={apply}
  oncancel={close}
>
  {#if shown.error}
    <ErrorPanel error={shown.error} />
  {:else if info}
    <div class="page">
      <span>{t('HAVOK_Register_Character', info.character)}</span>
      <div class="file">
        <span aria-hidden="true">{t('HAVOK_Register_File')}</span>
        <Select
          value={String(info.file)}
          options={info.files}
          label={t('HAVOK_Register_File')}
          tip={t('HAVOK_Register_File_TT')}
          onselect={(file) => run(api.call('behavior/registration/file', { ...of, file: Number(file) }))}
        />
      </div>
      <span>
        {t('HAVOK_Register_Summary', info.animations, info.toAdd, info.registered, info.notAdmitted, info.noSelector)}
      </span>
      <div class="checks">
        <Checkbox checked={registered} onchange={(checked) => (registered = checked)}>
          {t('HAVOK_Register_Show_Registered')}
        </Checkbox>
        <Checkbox
          checked={noSelector}
          tip={t('HAVOK_Register_Show_No_Selector_TT')}
          onchange={(checked) => (noSelector = checked)}
        >
          {t('HAVOK_Register_Show_No_Selector')}
        </Checkbox>
      </div>
      <Checkbox
        checked={isAll}
        tip={t('HAVOK_Register_Include_Not_Admitted_TT')}
        onchange={(checked) => (isAll = checked)}
      >
        {t('HAVOK_Register_Include_Not_Admitted')}
      </Checkbox>
      <div class="cells head" aria-hidden="true">
        <span></span>
        {#each columns as column (column)}
          <span class="kit-cut">{t(`HAVOK_Register_Column_${column}`)}</span>
        {/each}
      </div>
      <div class="list">
        <VirtualList
          source="behavior/registration"
          args={{ ...of, all: isAll, registered, noSelector }}
          label={t('HAVOK_Register_Column_Animation')}
          row={animation}
          selectable={false}
          outdated={(event) =>
            havok.isMine(event)
              ? 'rows'
              : event.kind === 'doc-changed' && event.project === api.id
                ? 'list'
                : undefined}
        >
          {#snippet empty()}<EmptyState title={t('HAVOK_Register_Nothing')} />{/snippet}
        </VirtualList>
      </div>
      <span>{t('HAVOK_Register_Will_Add', info.clips)}</span>
    </div>
  {/if}
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .file,
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 0.8rem;
    align-items: center;
  }

  .cells {
    display: grid;
    flex: 1;
    grid-template-columns: 1.4rem 1.1fr 1.3fr 4fr;
    gap: 0.6rem;
    align-items: center;
    min-width: 0;
  }

  .head {
    padding: 0.2rem 0.6rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  .list {
    height: 20rem;
  }

  .Add {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .Not_Admitted {
    color: var(--ImGui_Warning_Text_Color);
  }

  .No_Selector {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
