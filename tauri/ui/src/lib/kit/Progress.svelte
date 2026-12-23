<script lang="ts">
  import { t } from './backend.svelte'
  import IconButton from './IconButton.svelte'

  interface Props {
    /** From 0 to 1. Null when it isn't known. */
    value: number | null
    /** What is going on. */
    label: string
    /** What it is at now. */
    message?: string
    oncancel?: () => void
  }

  let { value, label, message, oncancel }: Props = $props()

  const percent = $derived(value === null ? undefined : Math.round(Math.max(0, Math.min(value, 1)) * 100))
</script>

<div class="progress">
  <div class="text">
    <span class="kit-cut">{label}</span>
    {#if message}<span class="kit-cut message">{message}</span>{/if}
    <span class="percent">{percent === undefined ? '' : `${percent} %`}</span>
    {#if oncancel}
      <IconButton plain icon="Times" label={t('INTERFACE_Message_Box_Cancel')} onclick={oncancel} />
    {/if}
  </div>
  <div
    class="track"
    role="progressbar"
    aria-label={label}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={percent}
  >
    <div
      class={['bar', { unknown: percent === undefined }]}
      style:width={percent === undefined ? '30%' : `${percent}%`}
    ></div>
  </div>
</div>

<style>
  .progress {
    min-width: 0;
  }

  .text {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-height: var(--kit-row);
  }

  .message {
    flex: 1;
    color: var(--kit-muted);
  }

  .percent {
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }

  .track {
    height: 0.25rem;
    overflow: hidden;
    background: var(--ImGui_Input_Background);
  }

  .bar {
    height: 100%;
    background: var(--kit-accent);
  }

  .unknown {
    animation: pass 1.4s linear infinite;
  }

  @keyframes pass {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(334%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .unknown {
      animation-duration: 6s;
    }
  }
</style>
