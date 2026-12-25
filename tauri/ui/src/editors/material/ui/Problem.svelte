<!-- One thing that is wrong with a material. A press goes to what it is about. -->
<script lang="ts">
  import { Button, Icon, t, tooltip } from '$lib/kit'
  import type { Severity } from '../../../bindings/ed-material/analysis'

  interface Props {
    severity: Severity
    /** The material, for a row of a list. That has one line. */
    of?: string
    text: string
    onclick?: () => void
  }
  const { severity, of, text, onclick }: Props = $props()
</script>

{#snippet content()}
  <span class={['problem', severity, { line: of }]} {@attach tooltip(of && { text, wide: true })}>
    <Icon name={severity === 'error' ? 'ExclamationCircle' : 'ExclamationTriangle'} />
    <span>
      {#if of}<span class="of">{of}</span>&ensp;{/if}{text}
    </span>
  </span>
{/snippet}

{#if onclick}
  <Button plain tip={of ? undefined : t('MAT_Check_Finding_TT')} {onclick}>{@render content()}</Button>
{:else}
  {@render content()}
{/if}

<style>
  .problem {
    display: flex;
    align-items: baseline;
    gap: 0.4rem;
    text-align: start;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .line {
    align-items: center;
    white-space: nowrap;
  }

  .line > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .of {
    color: var(--kit-muted);
  }
</style>
