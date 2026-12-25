<!-- The outline or one of the lists of a behavior. Files that are none, and all objects of one, have the tree of the Havok
     Editor. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { ErrorPanel } from '$lib/kit'
  import { defineShortcuts } from '$lib/shell'
  import AllObjects from '../../hkx/ui/Contents.svelte'
  import { actionsOf } from './actions.svelte'
  import Form from './Form.svelte'
  import Names from './Names.svelte'
  import Objects from './Objects.svelte'
  import Outline from './Outline.svelte'
  import Register from './Register.svelte'
  import { useBehavior, useScripts } from './shared.svelte'

  const behavior = useBehavior()
  const { api, havok, of, info, options } = behavior
  const shown = $derived(info.value)
  // The events and the properties say what the scripts have about them
  const scripts = useScripts(behavior)

  const actions = actionsOf(behavior)
  const context = 'behavior/contents'
  defineShortcuts([
    { id: 'Duplicate', context, run: () => actions.byKey('duplicate') },
    { id: 'Delete', context, run: () => actions.byKey('remove') },
    { id: 'Copy', context, run: () => actions.byKey('copy') },
    { id: 'Paste', context, run: () => actions.byKey('paste') },
  ])

  // The colours are for the file as it is: after an edit it is compared again, once no other comes for half a second
  let compared: string | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  const wanted = $derived(shown && shown.uncompared !== null ? `${shown.doc}/${shown.uncompared}` : undefined)
  $effect(() => {
    if (!wanted || wanted === compared) return
    const isFirst = compared?.split('/')[0] !== wanted.split('/')[0]
    clearTimeout(timer)
    timer = setTimeout(
      () => {
        compared = wanted
        void options.changes.run((more) => api.startTask('behavior/changes/load', of, more))
      },
      isFirst ? 0 : 500,
    )
    return () => clearTimeout(timer)
  })

  // The Properties window may be closed, which reads them otherwise. Once for each file: a failure isn't tried again and again
  let read: number | undefined
  const unread = $derived(shown?.contents === 'Animations' ? shown.animations.unread : null)
  $effect(() => {
    if (unread === null || unread === undefined || unread === read) return
    read = unread
    void untrack(() => options.animations.run((more) => api.startTask('havok/properties/load', havok.of, more)))
  })
</script>

{#if options.form}
  {#key options.form}<Form {behavior} form={options.form} onclose={() => (options.form = null)} />{/key}
{/if}
{#if shown?.isRegistering}<Register {behavior} />{/if}

{#if info.error && !shown}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else if shown === null || shown?.contents === 'Objects'}
  <AllObjects />
{:else if shown?.contents === 'Outline'}
  <Outline {behavior} info={shown} />
{:else if shown?.contents === 'Events' || shown?.contents === 'Variables'}
  {#key shown.contents}<Names {behavior} info={shown} hasScripts={!!scripts.value?.scripts.length} />{/key}
{:else if shown}
  {#key shown.contents}<Objects {behavior} info={shown} />{/key}
{/if}
