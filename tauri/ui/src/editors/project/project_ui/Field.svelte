<!-- A titled part of the form, with a sign for how it stands and what is wrong under it. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Icon, t, tooltip } from '$lib/kit'
  import type { Field, FormProblem } from '../../../bindings/ed-project/project_ui'

  interface Props {
    title: string
    tip: string
    /** Which of the problems are shown. Left out: it has none, and no sign. */
    field?: Field
    /** undefined: not checked yet. */
    problems?: FormProblem[]
    children: Snippet
  }

  let { title, tip, field, problems, children }: Props = $props()

  const mine = $derived(problems?.filter((problem) => problem.field === field) ?? [])
  const state = $derived(mine.some((problem) => !problem.isWarning) ? 'problem' : mine.length ? 'warning' : 'ready')
</script>

<section>
  <h4 {@attach tooltip(tip)}>
    {#if field && problems}
      <span class={state} role="img" aria-label={t(`PROJECT_Field_${state[0]!.toUpperCase()}${state.slice(1)}`)}>
        <Icon
          name={state === 'problem' ? 'TimesCircle' : state === 'warning' ? 'ExclamationTriangle' : 'CheckCircle'}
        />
      </span>
    {/if}
    {title}
  </h4>
  {@render children()}
  {#each mine as problem (problem.key)}
    <p class={problem.isWarning ? 'warning' : 'problem'}>{t(problem.key, ...problem.arguments)}</p>
  {/each}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  h4 {
    display: flex;
    align-items: center;
    align-self: flex-start;
    gap: 0.4rem;
    margin: 0;
    font-size: inherit;
    font-weight: 600;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .ready {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .warning {
    color: var(--ImGui_AliasName_Text);
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
