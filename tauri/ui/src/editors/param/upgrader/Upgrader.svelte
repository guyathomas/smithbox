<!-- Brings the project's params to the version of the game (`ParamUpgrader.cs`): check, look at the conflicts, apply. -->
<script lang="ts">
  import { resource, useProject, type Event } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Progress, t, tooltip, Tree } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Generator from './Generator.svelte'
  import { hasEnded, workOf } from './work.svelte'

  const api = useProject()
  const view = useView()

  const answer = resource(() => api.call('param/upgrade'), {
    outdated: (event) =>
      hasEnded(event, api.id) ||
      // `files-changed` also comes when the params were saved
      ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === api.id),
  })
  const upgrade = $derived(answer.value)

  const checking = workOf(api, 'param/upgrade/check')
  const applying = workOf(api, 'param/upgrade/apply')
  const busy = $derived(checking.runs || applying.runs)
  /** The last check. The next one begins without it. */
  const check = $derived((!checking.runs && upgrade?.check) || undefined)

  const status = $derived.by(() => {
    switch (check?.state) {
      case 'Ready':
        return t('PARAM_Upgrader_Status_Prepared', check.versions.length - 1, check.conflicts)
      case 'Outdated':
        return t('PARAM_Upgrader_Status_Outdated')
      case 'NotSaved':
        return t('PARAM_Upgrader_Save_Failed')
      case 'Applied':
        return t(check.conflicts ? 'PARAM_Upgrader_Status_Applied' : 'PARAM_Upgrader_Upgraded_Primary_Bank_Params')
      default:
        return ''
    }
  })
  const isWarning = $derived(check?.state === 'Outdated' || check?.state === 'NotSaved')

  /** The params whose conflicts are shown. */
  let open = $state<number[]>([])
  const toggle = (param: number, show: boolean) =>
    void (open = show ? [...open, param] : open.filter((id) => id !== param))

  const outdated = (event: Event) =>
    hasEnded(event, api.id) ? 'list' : event.kind === 'locale-changed' ? 'rows' : undefined
</script>

{#if answer.error && !upgrade}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if upgrade && !upgrade.isSupported}
  <EmptyState title={t('PARAM_Upgrader_Not_Supported')} />
{:else if upgrade}
  <div class="page">
    {#if upgrade.isNeeded}
      <p class="warning">
        {t('PARAM_Upgrader_Version_Mismatch_Hint', upgrade.projectVersion, upgrade.gameVersion)}
      </p>
    {/if}
    <p class="hint">{t('PARAM_Upgrader_Hint')}</p>

    <h3>{t('PARAM_Upgrader_Header_Version')}</h3>
    <div class="kit-selectable">
      <p>{t('PARAM_Upgrader_Primary_Version', upgrade.projectVersion)}</p>
      <p>{t('PARAM_Upgrader_Source_Version', upgrade.gameVersion)}</p>
    </div>

    <h3>{t('PARAM_Upgrader_Header_Actions')}</h3>
    {#if upgrade.isNeeded}
      <div class="buttons">
        <Button
          icon="Search"
          disabled={busy}
          tip={t('PARAM_Upgrader_Action_Check_for_Conflicts_TT')}
          onclick={() => checking.follow(api.startTask('param/upgrade/check'))}
        >
          {t('PARAM_Upgrader_Action_Check_for_Conflicts')}
        </Button>
        {#if check && check.state !== 'Applied'}
          <Button
            primary
            icon="Check"
            disabled={check.state === 'Outdated' ? t('PARAM_Upgrader_Status_Outdated') : busy}
            tip={t('PARAM_Upgrader_Action_Apply_Upgrade_TT')}
            onclick={() => applying.follow(api.startTask('param/upgrade/apply'))}
          >
            {t('PARAM_Upgrader_Action_Apply_Upgrade')}
          </Button>
        {/if}
      </div>
    {:else if !applying.runs}
      <p>{t('PARAM_Upgrader_No_Upgrade_Needed')}</p>
    {/if}

    {#if checking.runs}
      <Progress
        value={checking.progress}
        label={t('PARAM_Upgrader_Status_Preparing')}
        oncancel={() => checking.cancel()}
      />
    {:else if applying.runs}
      <Progress value={applying.progress} label={t('PARAM_Upgrader_Status_Applying')} />
    {:else}
      {#if upgrade.error}
        <ErrorPanel error={upgrade.error} />
      {:else if upgrade.missing}
        <div class="warning" role="status">
          <p>{t('PARAM_Upgrader_Status_No_Chain')}</p>
          <p>{t('PARAM_Upgrader_Missing_Step', upgrade.missing)}</p>
        </div>
      {:else if status}
        <p class={{ warning: isWarning }} role="status">{status}</p>
      {/if}
    {/if}

    {#if check}
      {#if check.replaced.length}
        <p class="warning">{t('PARAM_Upgrader_Replaced_Params', check.replaced.join(', '))}</p>
      {/if}
      {#if check.removed.length}
        <p class="warning">{t('PARAM_Upgrader_Removed_Params', check.removed.join(', '))}</p>
      {/if}
      <p>{t('PARAM_Upgrader_Steps', check.versions.join(' > '))}</p>
      {#if check.conflicts}
        <h3 {@attach tooltip(t('PARAM_Upgrader_Header_Conflicts_TT'))}>{t('PARAM_Upgrader_Header_Conflicts')}</h3>
        <div class="conflicts">
          <Tree
            source="param/upgrade/conflicts"
            args={{ view: view.view, open }}
            label={t('PARAM_Upgrader_Header_Conflicts')}
            multiple={false}
            {outdated}
            ontoggle={(row, show) => toggle(row.id, show)}
          >
            {#snippet row(row)}
              <span class="kit-cut" {@attach tooltip(row.heading ? undefined : row.cells[0])}>{row.cells[0]}</span>
            {/snippet}
          </Tree>
        </div>
      {:else}
        <p>{t('PARAM_Upgrader_No_Conflicts')}</p>
      {/if}
    {/if}

    <Generator {upgrade} />
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-height: 100%;
    padding: 0.6rem;
  }

  p,
  h3 {
    margin: 0;
  }

  h3 {
    margin-top: 0.4rem;
    font-size: inherit;
  }

  .hint {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .conflicts {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--kit-line);
  }
</style>
