<!-- Says when the root motion lifts the character while the game holds it to the ground (`AnimationGravityWarning.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, t, tooltip } from '$lib/kit'
  import { Job, navigate } from '$lib/shell'
  import type { GravityState } from '../../../bindings/ed-animation/checks'
  import { run, type Animations } from '../ui/shared.svelte'

  const { animations, clip }: { animations: Animations; clip: number } = $props()
  const { api, shared } = $derived(animations)
  const form = $derived(shared.bones)
  const answer = resource<GravityState | null>(() => api.startTask('animation/clip/gravity', { clip }).done, {
    outdated: (event) => animations.keysOutdated(event),
  })
  const reload = new Job<unknown>()

  function text({ problem, height, first, peak, windows }: GravityState) {
    const metres = height.toFixed(2)
    if (problem === 'NoTimeAct') return t('ANIM_Gravity_No_Time_Act', metres, first, peak)
    if (problem === 'NotDisabled') return t('ANIM_Gravity_Not_Disabled', metres, first, peak)
    return t('ANIM_Gravity_Partly', metres, first, peak, windows.map(([from, to]) => `${from}-${to}`).join(', '))
  }
  async function add(link: string) {
    await navigate(link, api.id)
    form.gravitySent = link
  }
  function check() {
    form.gravitySent = undefined
    void reload.run((options) => api.startTask('animation/time-acts/refresh', null, options))
  }
</script>

{#if answer.value}
  {const { add: link, suggestedEnd, importedFrom } = $derived(answer.value)}
  <div class="gravity" role="group" aria-label={t('ANIM_Gravity_Check_Again')}>
    <p class="warning" {@attach tooltip({ text: t('ANIM_Gravity_TT'), wide: true })}>{text(answer.value)}</p>
    {#if link && form.gravitySent === link}
      <p class="muted">{t('ANIM_Gravity_Add_Sent')}</p>
    {:else if link}
      <Button
        tip={importedFrom ? t('ANIM_Gravity_Add_Imported', importedFrom) : t('ANIM_Gravity_Add_TT')}
        disabled={!!importedFrom}
        onclick={() => run(add(link))}
      >
        {t('ANIM_Gravity_Add', 0, suggestedEnd ?? 0)}
      </Button>
    {/if}
    <Button tip={t('ANIM_Gravity_Check_Again_TT')} disabled={!!reload.running} onclick={check}>
      {t('ANIM_Gravity_Check_Again')}
    </Button>
    {#if reload.error}<p class="warning">{reload.error.message}</p>{/if}
  </div>
{/if}

<style>
  .gravity {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
