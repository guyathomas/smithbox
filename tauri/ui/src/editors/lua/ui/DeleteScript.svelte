<!-- What goes with a script that is deleted (`LuaScriptCommands.DrawDelete`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Checkbox, Dialog, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { LuaDeleteState, ShownLuaScript } from '../../../bindings/ed-lua/editor'

  let { api, script, onclose }: { api: ProjectApi; script: ShownLuaScript; onclose: () => void } = $props()

  let open = $state(true)
  let constants = $state(false)
  let plan = $state.raw<LuaDeleteState>()
  onMount(() => {
    api
      .call('lua/delete/plan', { script: untrack(() => script.script) })
      .then((answer) => ((constants = answer.suggestsConstants), (plan = answer)))
      .catch((error) => (report(error), onclose()))
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

{#if plan}
  <Dialog
    bind:open
    title={t('LUA_Struct_Delete_Title')}
    apply={t('LUA_Struct_Delete')}
    blocked={plan.refusal ?? false}
    danger
    onapply={() => api.call('lua/delete/apply', { script: script.script, constants })}
  >
    <div class="fields">
      <p>{plan.hint}</p>
      {#if plan.goals.length}
        <ul>
          {#each plan.goals as goal, index (index)}<li>{goal}</li>{/each}
        </ul>
      {/if}
      {#if plan.constants.length}
        <Checkbox
          checked={constants}
          onchange={(on) => void (constants = on)}
          tip={t('LUA_Struct_Remove_Constants_TT')}
        >
          {t('LUA_Struct_Remove_Constants')}
        </Checkbox>
        <ul>
          {#each plan.constants as constant, index (index)}<li>{constant}</li>{/each}
        </ul>
      {/if}
      {#if plan.refusal}<p class="problem" role="alert">{plan.refusal}</p>{/if}
    </div>
  </Dialog>
{/if}

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p,
  ul {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    padding-left: 1.2rem;
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
