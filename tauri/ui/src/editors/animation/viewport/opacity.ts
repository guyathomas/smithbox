import { callApp } from '$lib/api'
import { report } from '$lib/shell'

const key = 'Interface_AnimationEditor_Mesh_Opacity'

/** The configuration tool and the quick action have separate subscriptions.
 * Hiding immediately after editing must remember the value that was just
 * entered, even before the notification reaches the toolbar. */
export class Opacity {
  private tail = Promise.resolve()
  private shown = 1

  change(value?: number) {
    const update = async () => {
      let next = value
      if (next === undefined) {
        const saved = await callApp('settings/get', { keys: [key] })
        const current = saved[key] ?? 1
        if (current > 0) this.shown = current
        next = current > 0 ? 0 : this.shown
      }
      await callApp('settings/set', { values: { [key]: next } })
    }
    const done = this.tail.then(update)
    this.tail = done.catch(report)
    return done
  }
}

// The setting itself is shared across all animation views.
export const opacity = new Opacity()
