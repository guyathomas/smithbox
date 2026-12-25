<!-- The boxes of new, copied and deleted scripts. Each is about the script that the view shows. -->
<script lang="ts" module>
  export type Asked = 'new' | 'copy' | 'delete'
</script>

<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import type { LuaViewPanel, NewLuaScriptOf, ShownLuaScript } from '../../../bindings/ed-lua/editor'
  import DeleteScript from './DeleteScript.svelte'
  import NewScript from './NewScript.svelte'

  let { api }: { api: ProjectApi } = $props()

  type Shown =
    { kind: 'new'; of: NewLuaScriptOf; source: string; binder: string } | { kind: 'delete'; script: ShownLuaScript }
  let shown = $state.raw<Shown>()

  /** Asks about what the view shows by now. */
  export async function ask(what: Asked) {
    let panel: LuaViewPanel = await api.call('lua/view')
    if (panel.container && !panel.container.read) {
      await api.startTask('lua/view/open').done
      panel = await api.call('lua/view')
    }
    const { container, script } = panel
    const source = script?.name ?? ''
    const binder = container?.name ?? ''
    const kind = (script ?? container)?.kind === 'Logic' ? 'Logic' : 'Battle'
    if (what === 'new') {
      const into = container?.kind === 'Map' ? container.container : null
      shown = { kind: 'new', of: { copyOf: null, kind, into }, source, binder }
    } else if (script && what === 'copy') {
      shown = { kind: 'new', of: { copyOf: script.script, kind, into: null }, source, binder }
    } else if (script) shown = { kind: 'delete', script }
  }
  const close = () => (shown = undefined)
</script>

{#if shown?.kind === 'new'}<NewScript {api} {...shown} onclose={close} />{/if}
{#if shown?.kind === 'delete'}<DeleteScript {api} script={shown.script} onclose={close} />{/if}
