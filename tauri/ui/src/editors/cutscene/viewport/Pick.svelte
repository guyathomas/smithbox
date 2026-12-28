<script module lang="ts">
  let serial = 0
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { Button, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { Pick as Destination } from '../../../bindings/ed-cutscene/viewport'
  import { useScene } from './live.svelte'

  let {
    tool,
    cut,
    onpick,
  }: { tool: Destination; cut: number | null; onpick: (position: [number, number, number]) => void } = $props()
  const live = useScene()
  const active = $derived(live.active)
  const page = $derived(active?.picture)
  const ready = $derived(cut !== null && cut === page?.cut && !!page?.scenery?.collisions.length)
  let button = $state<HTMLButtonElement>()
  let pending = $state.raw<{ id: number; ticket: number; request: number; cancel: () => Promise<unknown> }>()
  const missed = $derived(pending && page?.pickRequest === pending.request && page.picked?.position === null)

  // A later mount, a different tool or a new cut must not consume an old click.
  $effect(() => {
    const click = pending
    if (!click) return
    if (!ready || active?.id !== click.id || page?.ticket !== click.ticket) {
      untrack(cancel)
      return
    }
    if (click.request !== page.pickRequest) {
      if (page.pickRequest > click.request) pending = undefined
      return
    }
    const hit = page.picked
    if (hit?.pick === tool && hit.position) {
      pending = undefined
      untrack(() => onpick(hit.position!))
    } else if (page.picking === null) pending = undefined
  })
  // Dock tabs can hide a panel without unmounting it. Its position
  // picker must let go of the next click as soon as the tool disappears.
  $effect(() => {
    const element = button
    if (!pending || !element) return
    const observer = new MutationObserver(() => {
      if (!element.checkVisibility({ visibilityProperty: true })) cancel()
    })
    for (let at: HTMLElement | null = element; at; at = at.parentElement) {
      observer.observe(at, { attributes: true, attributeFilter: ['class', 'style', 'hidden'] })
    }
    return () => observer.disconnect()
  })
  function cancel() {
    const click = pending
    pending = undefined
    if (click)
      void click.cancel().catch(() => {
        /* A changed picture already cancelled the pick. */
      })
  }
  onDestroy(cancel)

  function toggle() {
    if (pending) return cancel()
    if (!active || !ready) return
    const {
      id,
      choose,
      picture: { ticket },
    } = active
    const request = (serial = (serial + 1) >>> 0)
    const start = choose({ kind: 'Pick', for_tool: tool, request, active: true })
    pending = {
      id,
      ticket,
      request,
      cancel: () => start.then(() => choose({ kind: 'Pick', for_tool: tool, request, active: false })),
    }
    void start.catch((error) => {
      if (pending?.request === request) {
        pending = undefined
        report(error)
      }
    })
  }
</script>

<Button
  bind:element={button}
  primary={!!pending}
  aria-pressed={!!pending}
  tip={t(tool === 'Place' ? 'CUTSCENE_Place_Pick_TT' : 'CUTSCENE_Actor_Add_Pick_TT')}
  disabled={!ready && t('CUTSCENE_Place_Pick_No_Collision_TT')}
  onclick={toggle}
>
  {t(pending ? 'CUTSCENE_Place_Picking' : 'CUTSCENE_Place_Pick')}
</Button>
{#if missed}<span role="status">{t('CUTSCENE_Place_Pick_Missed')}</span>{/if}

<style>
  span {
    color: var(--kit-warning);
  }
</style>
