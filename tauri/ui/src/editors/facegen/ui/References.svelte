<!-- Who has the shown face, and who points at one that isn't there (`FaceReferencesView.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, Section, t, type MenuItem } from '$lib/kit'
  import type { FaceRow } from '../../../bindings/ed-facegen/facegen_core'
  import Links from './Links.svelte'
  import { outdatedFor, run, useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api } = faces
  const answer = resource(() => api.call('facegen/references'), { outdated: outdatedFor(api.id) })
  const found = $derived(answer.value)
  const users = $derived(found?.users ?? undefined)
  const missing = $derived(found?.missing ?? [])
  let open = $state(false)

  const canDress = (row: FaceRow) => row.param === 'CharaInitParam' && row.id >= 0
  function user(row: FaceRow) {
    const current = canDress(row) && row.id === found?.dressed
    return {
      row,
      current,
      note: current ? t('FACEGEN_References_Dressed') : undefined,
      tip: canDress(row) ? t('FACEGEN_References_Link_Dress_TT') : undefined,
    }
  }

  function menu(row: FaceRow, missing = false): MenuItem[] {
    return [
      {
        label: t('FACEGEN_References_Dress'),
        tip: t('FACEGEN_References_Dress_TT'),
        disabled: missing || !canDress(row),
        onselect: () => run(api.call('facegen/references/dress', row.row)),
      },
      {
        label: t('FACEGEN_References_Undress'),
        disabled: found?.dressed == null,
        onselect: () => run(api.call('facegen/references/dress', null)),
      },
      {
        label: t('FACEGEN_Open_In_Param_Editor'),
        onselect: () => faces.openInParams(row.param, row.id),
      },
    ]
  }
</script>

{#if answer.error && !found}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if found}
  <div class="page">
    {#if found.other !== null}
      <EmptyState title={t('FACEGEN_References_Other_Param', found.other)} />
    {:else if !users}
      <EmptyState title={t('FACEGEN_Properties_No_Face')} />
    {:else}
      <Section title={t('FACEGEN_References_Users', users.length)} tip={t('FACEGEN_References_Users_TT')}>
        {#if users.length}
          <Links
            rows={users.map(user)}
            {menu}
            label={t('FACEGEN_References_Users', users.length)}
            tip={t('FACEGEN_References_Link_TT')}
            onopen={(row) => faces.openInParams(row.param, row.id)}
          />
        {:else}
          <p>{t('FACEGEN_References_None')}</p>
        {/if}
      </Section>
    {/if}
    {#if missing.length}
      <Section title={t('FACEGEN_References_Missing', missing.length)} bind:open>
        {#if open}
          <p class="warning">{t('FACEGEN_References_Missing_TT')}</p>
          <Links
            rows={missing.map(({ row, face }) => ({ row, note: `→ ${face}` }))}
            menu={(row) => menu(row, true)}
            label={t('FACEGEN_References_Missing', missing.length)}
            tip={t('FACEGEN_References_Link_TT')}
            onopen={(row) => faces.openInParams(row.param, row.id)}
          />
        {/if}
      </Section>
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.4rem;
    overflow-y: auto;
  }

  p {
    margin: 0.2rem 0;
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
