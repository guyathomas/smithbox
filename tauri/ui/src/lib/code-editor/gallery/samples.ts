/** Made-up texts, and what a host would know about them. */
import type { CodeMarker, CommitResult, CompletionItem, HoverDoc, TextView } from '../types'

export const script = `-- What the guard of the bridge does
g_const = { Near = 4.5, Far = 12, Name = "Bridge guard" }

function Guard_Activate(ai, goal)
    local dist = ai:GetDist(TARGET_ENE_0)
    if dist <= g_const.Near then
        goal:AddSubGoal(GOAL_Attack, 5, 3000, TARGET_ENE_0)
    elseif dist <= g_const.Far then
        -- Walks up first
        for step = 1, 3 do
            goal:AddSubGoal(GOAL_Approach, 3, TARGET_ENE_0, step * 0.5)
        end
    else
        ai:SetNumber(0, ai:GetRand(1, 100))
    end
end

function Guard_Interrupt(ai, goal)
    return false
end
`

export const other = `function Hound_Activate(ai, goal)
\tgoal:AddSubGoal(GOAL_Wait, 1)
end
`

export const page = `<html>
  <body style="margin: 0">
    <!-- Shown while the game loads -->
    <p class="hint" title="A &amp; B">The way up is <b>behind the gate</b>&nbsp;&hellip;</p>
    <img src="menu_load_0001.dds">
  </body>
</html>
`

export const event = `# The fog gate of the arena
event 12002800 restart:
    IfFlagOff(0, FlagType: 0, Flag: 12002800)
    IfInsideArea(1, Entity: 10000, Region: 12002805)
    EndUnless(1)
    SetFlag(Flag: 12002801, State: 2)
    PlaySound("fog_close", 10000, 0x20)

event 12002810:
    AwardItem(ItemLot: X0_4)
end
`

export const eventMarkers: CodeMarker[] = [
  { line: 5, column: 28, endColumn: 36, severity: 'warning', message: 'State is 0 or 1, but this is 2.' },
  { line: 9, column: 4, severity: 'error', message: 'This game has no instruction AwardItem.' },
  { line: 10, column: 3, severity: 'error', message: '"end" stands alone. An event ends where the next one starts.' },
]

export const letter =
  '<font color="#e0b050">\u0631\u0633\u0627\u0644\u0629</font> \u0625\u0644\u0649 \u0627\u0644\u062D\u0627\u0631\u0633 (3):\n' +
  '\u0627\u0641\u062A\u062D <b>\u0627\u0644\u0628\u0648\u0627\u0628\u0629</b> \u0628\u0639\u062F \u0645\u0646\u062A\u0635\u0641 \u0627\u0644\u0644\u064A\u0644.\nThe same in English.'

const about: Record<string, HoverDoc> = {
  GetDist: {
    signature: 'ai:GetDist(target)',
    description:
      'How far the target is away.\n\nMeasured along the ground, from the middle of one to the middle of the other.',
    params: [{ name: 'target', format: 'TARGET_...', description: 'Whom it is about.' }],
    returns: 'the distance in metres',
  },
  GetRand: {
    signature: 'ai:GetRand(least, most)',
    description: 'A random whole number.',
    params: [
      { name: 'least', format: 'integer' },
      { name: 'most', format: 'integer', optional: true, description: '100 when it is left out.' },
    ],
    unverified: true,
  },
  AddSubGoal: { signature: 'goal:AddSubGoal(goal, seconds, ...)', notes: ['What follows depends on the goal.'] },
}

export const describe = (name: string) => about[name] ?? null

export const items: CompletionItem[] = [
  ...Object.entries(about).map(([label, doc]) => ({ label, kind: 'method' as const, detail: doc.signature })),
  { label: 'SetNumber', kind: 'method', detail: 'ai:SetNumber(slot, value)' },
  ...['GOAL_Attack', 'GOAL_Approach', 'GOAL_Wait', 'TARGET_ENE_0', 'TARGET_SELF'].map((label) => ({
    label,
    kind: 'constant' as const,
    detail: 'A number of the game.',
  })),
]

/** Refuses a text whose brackets don't match, as Rust would refuse one that doesn't compile. */
export function check(text: TextView): CommitResult | null {
  const open: { sign: string; line: number; column: number }[] = []
  const pairs: Record<string, string> = { ')': '(', '}': '{', ']': '[' }
  for (let line = 0; line < text.lineCount; line++) {
    for (const { 0: sign, index: column } of text.line(line).matchAll(/[()[\]{}]/g)) {
      if (!(sign in pairs)) open.push({ sign, line, column })
      else if (open.at(-1)?.sign === pairs[sign]) open.pop()
      else return { state: 'refused', message: `Nothing is open for this "${sign}".`, at: { line, column } }
    }
  }
  const left = open.at(-1)
  return left ? { state: 'refused', message: `This "${left.sign}" is never closed.`, at: left } : null
}
