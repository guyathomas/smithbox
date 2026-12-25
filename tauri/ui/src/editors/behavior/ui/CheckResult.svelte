<!-- What a check of a script found, each with a jump to its line. -->
<script lang="ts">
  import { IconButton, t, tooltip } from '$lib/kit'
  import type { CheckedBehaviorScript } from '../../../bindings/ed-havok/scripts'

  interface Props {
    result: CheckedBehaviorScript
    /** The number of the last line. */
    last: number
    /** The line is from 0. */
    onshow: (line: number) => void
    onclose: () => void
  }
  let { result, last, onshow, onclose }: Props = $props()
  const errors = $derived(result.problems.filter(({ severity }) => severity === 'Error').length)
</script>

<div class="result" role="group" aria-label={t('HAVOK_Script_Check')}>
  <div class="summary">
    <span
      class={errors ? 'Error' : 'passed'}
      {@attach tooltip({ text: t('HAVOK_Script_Check_Limits_TT'), wide: true })}
    >
      {errors
        ? t('HAVOK_Script_Check_Failed', errors, result.problems.length - errors)
        : t('HAVOK_Script_Check_Passed', result.functions, result.names, result.seconds.toFixed(2))}
    </span>
    <IconButton icon="Times" label={t('HAVOK_Script_Check_Close')} plain onclick={onclose} />
  </div>
  {#if result.problems.length}
    <ul>
      {#each result.problems as { severity, line, message }, at (at)}
        <li class={severity}>
          {#if line === null}
            {message}
          {:else}
            <button type="button" disabled={line > last} onclick={() => onshow(line - 1)}>
              {t('HAVOK_Script_Check_At_Line', line, message)}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .result {
    flex: none;
    margin: 0 0.3rem 0.3rem;
    padding: 0.2rem 0.5rem;
    border: 1px solid var(--kit-line);
  }

  .summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  /* Six rows, as in C# */
  ul {
    max-height: calc(6 * var(--kit-row));
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  .passed {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .Error {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .Warning {
    color: var(--ImGui_ModifiedFilter_Text);
  }

  button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  button:hover:enabled {
    text-decoration: underline;
  }
</style>
