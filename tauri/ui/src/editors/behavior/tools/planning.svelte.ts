import type { AssignForm, MassEditForm } from './state.svelte'

type PlanOf<F> = F extends { planned: { plan: infer P } | null } ? NonNullable<P> : never

/**
 * Plans what is wanted for what was found, again after every change. Call it while the component is made; `wanted` is null
 * while there is nothing to plan. It says whether the plan is the one for what is wanted now.
 */
export function usePlan<F extends AssignForm | MassEditForm, W>(
  form: F,
  found: () => number | null,
  wanted: () => W | null,
  make: (found: number, wanted: W) => Promise<PlanOf<F>>,
  call: (act: () => Promise<unknown>) => Promise<void>,
) {
  let planning = $state(false)
  const about = $derived(JSON.stringify([found(), wanted()]))
  $effect(() => {
    const [id, now] = [found(), wanted()]
    // One at a time, or an older one could be the last to arrive
    if (planning || id === null || now === null || form.planned?.about === about) return
    const mine = about
    planning = true
    void call(async () => {
      let plan: PlanOf<F> | null = null
      try {
        plan = await make(id, now)
      } finally {
        // Also after a failure, or it would be tried again and again
        ;(form as { planned: unknown }).planned = { about: mine, plan }
      }
    }).then(() => (planning = false))
  })
  return {
    /** The last one, which can still be that for other inputs. */
    get plan() {
      return found() === null || wanted() === null ? null : ((form.planned?.plan ?? null) as PlanOf<F> | null)
    },
    get isReady() {
      return form.planned?.about === about && !!form.planned.plan
    },
  }
}
