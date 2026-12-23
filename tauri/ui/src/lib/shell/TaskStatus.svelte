<!-- What the program is busy with. A press shows all of it, with a way to cancel. -->
<script lang="ts">
  import { Popup, Progress, t } from '$lib/kit'
  import { shell } from './state.svelte'

  let open = $state(false)
  let button = $state<HTMLButtonElement>()

  /** One that is over before it can be read isn't worth a flash. */
  let slow = $state(false)
  const any = $derived(shell.tasks.length > 0)
  $effect(() => {
    if (!any) {
      slow = open = false
      return
    }
    const timer = setTimeout(() => (slow = true), 250)
    return () => clearTimeout(timer)
  })

  const first = $derived(shell.tasks[0])
</script>

{#if slow && first}
  <button
    type="button"
    bind:this={button}
    aria-expanded={open}
    aria-label={t('SHELL_Tasks')}
    onclick={() => (open = !open)}
  >
    <Progress
      value={first.progress}
      label={shell.tasks.length > 1 ? `${first.title} (+${shell.tasks.length - 1})` : first.title}
    />
  </button>
  <Popup bind:open anchor={button} role="dialog" aria-label={t('SHELL_Tasks')}>
    <div class="all">
      {#each shell.tasks as task (task.id)}
        <Progress
          value={task.progress}
          label={task.title}
          message={task.message}
          oncancel={() => shell.cancelTask(task.id)}
        />
      {/each}
    </div>
  </Popup>
{/if}

<style>
  button {
    flex: none;
    width: 17rem;
    margin: 0 0.4rem;
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--kit-small);
    text-align: start;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .all {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    width: 28rem;
    padding: 0.6rem 0.8rem;
  }
</style>
