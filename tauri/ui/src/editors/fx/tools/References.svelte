<!-- What uses the selected effect, and what it starts (`FxReferencesTool.cs`). -->
<script lang="ts">
  import './tools.css'
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Progress, Section, t } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { FxLink } from '../../../bindings/ed-fx/edits'
  import Scan from '../ui/Scan.svelte'
  import { nameOf, run, useEffects } from '../ui/shared.svelte'
  import Links from './Links.svelte'

  const effects = useEffects()
  const { api, shared } = effects
  const job = shared.references
  const shown = $derived(effects.info.value?.shown ?? null)
  const doc = $derived(shown?.doc)
  const id = $derived(shown?.id)

  const known = resource(
    () => {
      void shared.lookups.round
      return doc === undefined ? Promise.resolve(undefined) : api.call('fx/lookups/used-by', { doc })
    },
    { outdated: effects.isChange },
  )
  const scanned = resource(
    () => {
      void job.round
      return api.call('fx/references/info')
    },
    { outdated: effects.isChange },
  )
  const others = resource(() => {
    void job.round
    return id === undefined ? Promise.resolve([]) : api.call('fx/references/uses', { id })
  })

  const open = (command: string) => () => run(navigate(command, api.id))
  const links = (all: FxLink[]) =>
    all.map((link) =>
      link.doc === null
        ? { label: t('FX_EffectList_Missing_Effect', link.name) }
        : { label: nameOf(link), open: () => effects.go(link.id) },
    )
  const scan = () => void job.run((options) => api.startTask('fx/references/scan', undefined, options))
</script>

<div class="fx-tool">
  <p class="muted">{t('FX_ReferencesTool_Hint')}</p>
  {#if !shown}
    <p>{t('FX_ReferencesTool_No_Effect')}</p>
  {:else}
    <p>{nameOf(shown)}</p>
    {#if known.error}<ErrorPanel error={known.error} compact onretry={known.refresh} />{/if}
    {#if known.value}
      {const { isScanned, startedBy, starts, params } = $derived(known.value)}
      <Section title={t('FX_ReferencesTool_Effects_Header')} tip={t('FX_ReferencesTool_Effects_Header_TT')}>
        {#if isScanned}
          <Links links={links(startedBy)} label={t('FX_ReferencesTool_Effects_Header')} />
        {:else}
          <Scan {effects} />
        {/if}
      </Section>
      <Section title={t('FX_ReferencesTool_Starts_Header')} tip={t('FX_ReferencesTool_Starts_Header_TT')}>
        <Links links={links(starts)} label={t('FX_ReferencesTool_Starts_Header')} />
      </Section>
      <Section title={t('FX_ReferencesTool_Params_Header')} tip={t('FX_ReferencesTool_Params_Header_TT')}>
        {#if params}
          <Links
            links={params.map(({ param, row, rowName, field, command }) => ({
              label: `${param} ${row}${rowName && `  ${rowName}`} : ${field}`,
              open: open(command),
            }))}
            label={t('FX_ReferencesTool_Params_Header')}
          />
        {:else}
          <p>{t('FX_EffectList_Params_Unavailable')}</p>
        {/if}
      </Section>
    {/if}
    <Section title={t('FX_ReferencesTool_External_Header')} tip={t('FX_ReferencesTool_External_Header_TT')}>
      <div class="scan">
        {#if job.running}
          <Progress
            value={job.info?.progress ?? null}
            label={t('FX_ReferencesTool_Scan')}
            message={job.info?.message}
            oncancel={() => job.cancel()}
          />
        {:else}
          {const last = $derived(scanned.value)}
          {#if job.error ?? scanned.error ?? others.error}
            <ErrorPanel error={job.error ?? scanned.error ?? others.error} compact />
          {/if}
          {#if last}
            <p>
              {t(
                'FX_ReferencesTool_External_Status',
                new Date(last.scannedAt).toLocaleString(),
                last.uses,
                last.sources,
              )}
            </p>
            {#if last.isStale}<p class="warning">{t('FX_ReferencesTool_External_Stale')}</p>{/if}
            <Links
              links={(others.value ?? []).map(({ Kind, Label, Command }) => ({
                label: `[${Kind}]  ${Label}`,
                ...(Command === null ? { why: t('FX_ReferencesTool_No_Command') } : { open: open(Command) }),
              }))}
              label={t('FX_ReferencesTool_External_Header')}
            />
          {:else if last === null}
            <p>{t('FX_ReferencesTool_External_Not_Scanned')}</p>
          {/if}
          <div>
            <Button tip={t('FX_ReferencesTool_Scan_TT')} onclick={scan}>
              {t(last ? 'FX_ReferencesTool_Rescan' : 'FX_ReferencesTool_Scan')}
            </Button>
          </div>
        {/if}
      </div>
    </Section>
  {/if}
</div>

<style>
  .scan {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
</style>
