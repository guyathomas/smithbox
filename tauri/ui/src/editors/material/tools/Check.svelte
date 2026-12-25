<!-- Looks for materials that can't be saved or that no game would have (`MatCheckTool.cs`). -->
<script lang="ts">
  import { Button, Progress, Rows, Section, t } from '$lib/kit'
  import type { CheckScope } from '../../../bindings/ed-material/analysis'
  import Problem from '../ui/Problem.svelte'
  import { run, useMaterials } from '../ui/shared.svelte'

  const materials = useMaterials()
  const { api, view } = materials
  const form = materials.shared.checks
  const binder = $derived(materials.panel?.binder ?? null)
  const scopes = [
    ['unsaved', 'MAT_CheckTool_Scope_Modified'],
    ['binder', 'MAT_CheckTool_Scope_Binder'],
    ['all', 'MAT_CheckTool_Scope_All'],
  ] as const
  const scope = $derived.by((): CheckScope | undefined => {
    if (form.scope !== 'binder') return { kind: form.scope }
    return binder === null ? undefined : { kind: 'binder', binder }
  })

  const check = () => {
    const wanted = scope
    if (!wanted) return
    void form.job.run((options) => {
      const task = api.startTask('material/check', { scope: wanted }, options)
      void task.done.then(
        (results) => (form.results = results),
        () => undefined,
      )
      return task
    })
  }
  const problems = $derived(form.results?.problems ?? [])
</script>

{#snippet problem(at: number)}
  {const found = $derived(problems[at])}
  {#if found}
    <Problem
      severity={found.severity}
      of={found.shortName}
      text={found.text}
      onclick={() => run(materials.show(found.file, found.target))}
    />
  {/if}
{/snippet}

<div class="page">
  <p class="muted">{t('MAT_CheckTool_Hint')}</p>
  <Section title={t('MAT_CheckTool_Scope_Header')} tip={t('MAT_CheckTool_Scope_Header_TT')}>
    <div class="scopes" role="radiogroup" aria-label={t('MAT_CheckTool_Scope_Header')}>
      {#each scopes as [value, text] (value)}
        <label>
          <input type="radio" name="material-check-{view.view}" {value} bind:group={form.scope} />
          {t(text)}
        </label>
      {/each}
    </div>
    {#if !scope}<p>{t('MAT_CheckTool_No_Binder')}</p>{/if}
  </Section>
  <div>
    <Button tip={t('MAT_CheckTool_Run_TT')} disabled={!scope || form.job.running} onclick={check}>
      {t('MAT_CheckTool_Run')}
    </Button>
  </div>
  <Section title={t('MAT_CheckTool_Results_Header')} tip={t('MAT_CheckTool_Results_Header_TT')}>
    {#if form.job.running}
      <Progress
        value={form.job.info?.progress ?? null}
        label={t('MAT_CheckTool_Run')}
        oncancel={() => form.job.cancel()}
      />
    {:else if form.job.error}
      <p class="error" role="alert">{form.job.error.message}</p>
    {:else if form.results}
      <p>
        {t(
          'MAT_CheckTool_Results_Summary',
          form.results.checked,
          form.results.errors,
          problems.length - form.results.errors,
        )}
      </p>
      {#if problems.length}
        <div class="problems">
          <Rows count={problems.length} row={problem} aria-label={t('MAT_CheckTool_Results_Header')} />
        </div>
      {/if}
    {:else}
      <p class="muted">{t('MAT_CheckTool_Not_Run')}</p>
    {/if}
  </Section>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  .scopes {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .problems {
    display: grid;
    height: 24rem;
    border: 1px solid var(--kit-line);
    resize: vertical;
    overflow: hidden;
  }

  p {
    margin: 0 0 0.3rem;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
