import type { Stats } from '../../../bindings/ed-model/character_scale'

/** Count actual rows. The number of behavior variations belongs in the attack tooltip. */
export function copies(rows: Stats) {
  const tables: [string, number][] = [
    ['NpcParam', rows.npcCopies],
    ['NpcThinkParam', rows.thinkCopies],
    ['BehaviorParam', rows.behaviorCopies],
    ['AtkParam_Npc', rows.attackForks],
    ['LockCamParam', rows.cameraForks],
  ]
  return {
    total: tables.reduce((total, [, count]) => total + count, 0),
    details: tables
      .filter(([, count]) => count > 0)
      .map(([table, count]) => table + ' ×' + count)
      .join(', '),
  }
}
