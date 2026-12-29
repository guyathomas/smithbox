import type { Opened, TableSpeed } from '../../../../bindings/app/frame-speed'
import type { Result, Setup } from './measure'
import { addedDelay, assess, production } from './gate'

/** Saved more than once while it grows, so that there is something to send back whatever happens. */
export interface Report {
  opened?: Opened
  /** Median input-to-submit time in the C# program on the same PC. */
  baseline?: number
  quick?: boolean
  complete?: boolean
  refresh: number
  results: (Result | { setup: Setup; error: string })[]
  tables: TableSpeed[]
  /** Of a picture with many textures in one draw. `null` if it could not be drawn. */
  wrongPixels?: number | null
  strict: string | null
  /** Only the desktop program measures the webview used by the editor. */
  webview: boolean
  /** The window was hidden for a time, so the numbers are too low. */
  wasHidden: boolean
  /** A visible window can still lose focus to another program. */
  lostFocus: boolean
  /** Why it ended early. */
  failure?: string
}

const short = (value: number) => (Number.isFinite(value) ? value.toFixed(2) : 'n/a')

export const heads = ['fps', 'delay', 'p95', 'gap', 'draw', 'card', 'paint'] as const

export function numbers(result: Result): string[] {
  const { fps, latency, latencySlow, gap, draw, wait, paint } = result
  return [fps, latency, latencySlow, gap, draw, wait, paint].map(short)
}

export function nameOf({ name, planes, ahead }: Setup): string {
  return `${name}, ${planes ? 'planes' : 'RGBA'}, ${ahead} ahead`
}

function mixed(wrongPixels: number | null | undefined): string {
  if (wrongPixels === undefined) return 'not tried'
  if (wrongPixels === null) return 'could NOT be drawn'
  return wrongPixels === 0 ? 'right' : `WRONG in ${wrongPixels} pixels`
}

export function write(report: Report): string {
  const { opened, refresh, results, tables, wrongPixels, strict, webview, wasHidden, lostFocus, failure } = report
  const gate = assess(report)
  const sample = production(report)
  const delta = addedDelay(report, sample)
  const line = (name: string, cells: string[]) => name.padEnd(48) + cells.map((cell) => cell.padStart(9)).join('')
  return [
    'Smithbox: speed of the 3D view',
    '',
    ...(opened
      ? [`Program   ${opened.version}`, `Card      ${opened.card}`, `Features  ${opened.features.join(', ')}`]
      : ['Card      none that can be used']),
    `Browser   ${navigator.userAgent}`,
    `Window    ${webview ? 'desktop webview' : 'external browser'}`,
    ...(opened
      ? [
          `Adapter   ${opened.adapterType}, ${opened.debugBuild ? 'debug' : 'release'} build, ${report.quick ? 'short' : 'normal'} run`,
        ]
      : []),
    `Screen    ${screen.width} x ${screen.height} at ${devicePixelRatio}, ${refresh.toFixed(0)} Hz`,
    ...(opened ? [`Scene     ${opened.objects} objects, ${opened.triangles} triangles`] : []),
    `Socket with the browser's checks of the local network: ${strict ?? 'no answer'}`,
    `Many textures in one draw: ${mixed(wrongPixels)}`,
    ...(wasHidden ? ['The window was hidden for a time, so the numbers are too low.'] : []),
    ...(lostFocus ? ['The window was out of focus during the run.'] : []),
    ...(failure ? [`It ended early: ${failure}`] : []),
    '',
    `1080p delivery    ${gate.status}`,
    gate.reason,
    ...(sample
      ? [
          `Measured setup    ${nameOf(sample.setup)}`,
          `Delivered         ${short(sample.fps)} fps over ${short(sample.elapsed)} ms`,
          `Median delay      ${short(sample.latency)} ms over ${sample.inputs} moves`,
        ]
      : []),
    `C# median delay   ${report.baseline === undefined ? 'not supplied' : short(report.baseline) + ' ms'}`,
    `Added delay       ${delta === undefined ? 'unknown' : short(delta) + ' ms'}`,
    'Targets           at least 45 fps and at most 35 ms more than C#',
    '',
    'Delay and p95 measure input to canvas submission. They exclude monitor scanout.',
    line('Pictures, times in ms', [...heads, 'pictures', 'moves', 'elapsed']),
    ...results.map((result) =>
      line(
        nameOf(result.setup),
        'error' in result
          ? [`  ${result.error}`]
          : [...numbers(result), String(result.pictures), String(result.inputs), short(result.elapsed)],
      ),
    ),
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
