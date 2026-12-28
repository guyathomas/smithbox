/** The lines of the log, as `LoggerUI.cs` keeps them: one list for what happened and one for what went wrong. */
import { callApp, onEvent, onMissedEvents, type LogLevel, type LogLine } from '$lib/api'

export interface Entry {
  key: number
  time: string
  level: LogLevel
  source: string
  text: string
  details: string | null
  /** The same line several times in a row is one entry. */
  count: number
  /** When it came, for the fading. */
  at: number
}

export type LogName = 'actions' | 'warnings'

/** More than anybody reads; the file has them all. */
const MOST = 5000
/** So many more come before the oldest go. That moves all others up, so with every line it froze the page. */
const SPARE = 1000

const lists = $state<Record<LogName, Entry[]>>({ actions: [], warnings: [] })
export const log: Readonly<Record<LogName, readonly Entry[]>> = lists

/** Only dictionary warnings are optional. Archive errors and unrelated warnings must stay visible. */
export function fileDictionaryWarning(entry: Entry) {
  return entry.level === 'Warning' && entry.source === 'sb_project::vfs::file_dictionary'
}

/** Lines that ask for a message box. The shell takes them away. */
export const loud = $state<LogLine[]>([])

let newest = -1
let nextKey = 0
/** Lines that came while the older ones were asked for. */
let early: LogLine[] | undefined

/** The last line that got a message box. A page that is loaded again doesn't show it a second time. */
const SHOWN = 'smithbox-loud'

function add(line: LogLine) {
  if (line.number <= newest) return
  newest = line.number
  // As in the C# program, whose log begins at this level
  if (line.level === 'Debug') return
  if (line.priority === 'High' && line.number > Number(sessionStorage.getItem(SHOWN) ?? -1)) {
    sessionStorage.setItem(SHOWN, String(line.number))
    loud.push(line)
  }
  put(line.level, line.time, line.source, line.text, line.details)
}

function put(level: LogLevel, time: string, source: string, text: string, details: string | null) {
  const list = lists[level === 'Warning' || level === 'Error' ? 'warnings' : 'actions']
  const last = list.at(-1)
  const entry = { key: nextKey++, time, level, source, text, details, count: 1, at: Date.now() }
  if (last && last.text === text && last.level === level && last.source === source)
    list[list.length - 1] = { ...entry, count: last.count + 1 }
  else list.push(entry)
  if (list.length > MOST + SPARE) list.splice(0, list.length - MOST)
}

/** A line of the page's own. */
export function addLine(level: LogLevel, text: string, details: string | null = null) {
  put(level, new Date().toTimeString().slice(0, 8), '', text, details)
}

export function clearLog(name: LogName) {
  lists[name] = []
}

/** A line as the C# program writes it. */
export function lineText({ time, count, source, text, details }: Entry, withSource: boolean): string {
  const times = count > 1 ? ` [x${count}]` : ''
  return `[${time}]${times}${withSource && source ? ` [${source}]` : ''} ${text}${details ? `\n${details}` : ''}`
}

async function catchUp() {
  if (early) return
  early = []
  try {
    const lines = await callApp('log/lines', newest < 0 ? {} : { after: newest })
    lines.forEach((line) => add(line))
  } finally {
    const rest = early
    early = undefined
    rest.forEach((line) => add(line))
  }
}

export async function startLog(): Promise<() => void> {
  newest = -1
  lists.actions = []
  lists.warnings = []
  loud.length = 0
  const stops = [
    onEvent('log', (line) => (early ? early.push(line) : add(line))),
    onMissedEvents(() => void catchUp().catch(() => {})),
  ]
  await catchUp().catch((error: unknown) => addLine('Error', String(error)))
  return () => stops.forEach((stop) => stop())
}
