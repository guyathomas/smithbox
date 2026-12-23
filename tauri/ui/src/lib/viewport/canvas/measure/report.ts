import type { Opened, TableSpeed } from '../../../../bindings/app/frame-speed'
import type { Result, Setup } from './measure'

/** Saved more than once while it grows, so that there is something to send back whatever happens. */
export interface Report {
  opened?: Opened
  refresh: number
  results: (Result | { setup: Setup; error: string })[]
  tables: TableSpeed[]
  /** Of a picture with many textures in one draw. `null` if it could not be drawn. */
  wrongPixels?: number | null
  strict: string | null
  /** The window was hidden for a time, so the numbers are too low. */
  wasHidden: boolean
  /** Why it ended early. */
  failure?: string
}

const short = (value: number) => (value < 10 ? value.toFixed(1) : value.toFixed(0))

export const heads = ['fps', 'delay', 'slowest', 'gap', 'draw', 'card', 'paint'] as const

export function numbers(result: Result): string[] {
  const { fps, latency, latencySlow, gap, draw, wait, paint } = result
  return [fps, latency, latencySlow, gap, draw, wait, paint].map(short)
}

export function nameOf({ name, planes, ahead }: Setup): string {
  return `${name}, ${planes ? 'planes' : 'RGBA'}, ${ahead} ahead`
}

/** At 1080p: 45 new pictures a second (tauri/docs/map-renderer.md §1.3). */
export function isFastEnough({ results, refresh }: Report): boolean {
  const best = results.flatMap((result) => ('fps' in result && result.setup.name === '1080p' ? [result.fps] : []))
  // A screen can be slower than that
  return Math.max(0, ...best) >= Math.min(45, refresh * 0.9)
}

function mixed(wrongPixels: number | null | undefined): string {
  if (wrongPixels === undefined) return 'not tried'
  if (wrongPixels === null) return 'could NOT be drawn'
  return wrongPixels === 0 ? 'right' : `WRONG in ${wrongPixels} pixels`
}

export function write(report: Report): string {
  const { opened, refresh, results, tables, wrongPixels, strict, wasHidden, failure } = report
  const line = (name: string, cells: string[]) => name.padEnd(48) + cells.map((cell) => cell.padStart(9)).join('')
  return [
    'Smithbox: speed of the 3D view',
    '',
    ...(opened
      ? [`Program   ${opened.version}`, `Card      ${opened.card}`, `Features  ${opened.features.join(', ')}`]
      : ['Card      none that can be used']),
    `Browser   ${navigator.userAgent}`,
    `Screen    ${screen.width} x ${screen.height} at ${devicePixelRatio}, ${refresh.toFixed(0)} Hz`,
    ...(opened ? [`Scene     ${opened.objects} objects, ${opened.triangles} triangles`] : []),
    `Socket with the browser's checks of the local network: ${strict ?? 'no answer'}`,
    `Many textures in one draw: ${mixed(wrongPixels)}`,
    ...(wasHidden ? ['The window was hidden for a time, so the numbers are too low.'] : []),
    ...(failure ? [`It ended early: ${failure}`] : []),
    '',
    `Fast enough (45 fps at 1080p): ${isFastEnough(report) ? 'yes' : 'NO'}`,
    '',
    line('Pictures, times in ms', [...heads]),
    ...results.map((result) => line(nameOf(result.setup), 'error' in result ? [`  ${result.error}`] : numbers(result))),
    '',
    line('Tables of textures, times in ms', ['make', '1 pass', '8 passes']),
    ...tables.map((table) =>
      line(
        `${table.textures} textures`,
        [table.make, table.onePass, table.eightPasses].map((time) => time?.toFixed(2) ?? 'failed'),
      ),
    ),
    '',
  ].join('\r\n')
}
