/** `LoadMemoryBudget.cs`: how much of a map may be read at once. */
import type { Settings } from '../../../bindings/sb-settings/settings'

export const profiles = ['Low', 'Balanced', 'High', 'Unlimited', 'Custom']
export const CUSTOM = 4

/** In MB, and how many containers are read at once. 0 is no limit. */
export function memoryLimits(settings: Settings, cores: number): { budget: number; readers: number } {
  switch (settings.Viewport_Load_Memory_Profile) {
    case 0:
      return { budget: 512, readers: 2 }
    case 1:
      return { budget: 1024, readers: Math.max(2, Math.floor(cores / 2)) }
    case 2:
      return { budget: 8192, readers: Math.max(2, cores) }
    case 3:
      return { budget: 0, readers: 0 }
    default:
      return {
        budget: Math.max(0, settings.Viewport_Load_Memory_Budget_MB),
        readers: Math.max(0, settings.Viewport_Load_Container_Readers),
      }
  }
}
