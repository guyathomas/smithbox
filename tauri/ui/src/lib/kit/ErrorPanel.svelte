<!-- What went wrong, with the details for a bug report. -->
<script lang="ts">
  import { ApiError, platform } from '$lib/api'
  import { t } from './backend.svelte'
  import Button from './Button.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    error: unknown
    title?: string
    /** One line, for above content that is still of use. */
    compact?: boolean
    onretry?: () => void
  }

  let { error, title, compact = false, onretry }: Props = $props()

  const problem = $derived(typeof error === 'string' ? error : ApiError.from(error).message)
  const details = $derived.by(() => {
    if (typeof error === 'string') return ''
    if (error instanceof ApiError) return error.details ?? ''
    return error instanceof Error ? (error.stack ?? '') : (ApiError.from(error).details ?? '')
  })
  let copyFailed = $state('')

  async function copy() {
    copyFailed = ''
    try {
      await platform.writeClipboard([title, problem, details].filter(Boolean).join('\n\n'))
    } catch (error) {
      copyFailed = ApiError.from(error).message
    }
  }
</script>

<div class={['panel', { compact }]} role="alert">
  <span class="sign"><Icon name="ExclamationTriangle" /></span>
  <div class="text">
    {#if title}<strong>{title}</strong>{/if}
    <span class="kit-selectable problem">{problem}</span>
    {#if details && !compact}
      <details>
        <summary>{t('KIT_Details')}</summary>
        <pre class="kit-selectable">{details}</pre>
      </details>
    {/if}
    {#if copyFailed}<span>{copyFailed}</span>{/if}
  </div>
  <div class="buttons">
    {#if onretry}<Button icon="Refresh" onclick={onretry}>{t('EDITOR_Fault_Retry')}</Button>{/if}
    <Button icon="FilesO" onclick={copy} tip={t('EDITOR_Fault_Copy_TT')} aria-label={t('EDITOR_Fault_Copy')} />
  </div>
</div>

<style>
  .panel {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    padding: 0.6rem 0.8rem;
    border-left: 3px solid var(--kit-error);
    background: color-mix(in srgb, var(--kit-error) 10%, var(--ImGui_ChildBg));
  }

  .compact {
    padding: 0.2rem 0.5rem;
  }

  .sign {
    color: var(--kit-error);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
  }

  .problem {
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  summary {
    color: var(--kit-muted);
  }

  pre {
    max-height: 14rem;
    margin: 0.3rem 0 0;
    overflow: auto;
    font: var(--kit-small) / 1.4 var(--kit-mono);
    white-space: pre-wrap;
  }

  .buttons {
    display: flex;
    gap: 0.3rem;
  }
</style>
