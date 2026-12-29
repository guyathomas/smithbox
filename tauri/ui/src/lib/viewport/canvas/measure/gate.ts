import type { Result } from './measure'
import type { Report } from './report'

export const minimumFps = 45
export const maximumAddedDelay = 35

/** The editor's production path. The other setups diagnose transfer, scaling
 * and readback costs. Combining a fast rate from one with a short delay from
 * another cannot establish that the editor meets both requirements. */
export function production({ results }: Report): Result | undefined {
  for (const result of results) {
    const { size, planes, scale, ahead, commands, desynchronized } = result.setup
    if (
      'fps' in result &&
      size[0] === 1920 &&
      size[1] === 1080 &&
      planes &&
      (scale ?? 1) === 1 &&
      ahead === 2 &&
      !commands &&
      !desynchronized
    )
      return result
  }
}

interface Outcome {
  status: 'pass' | 'fail' | 'unverified'
  reason: string
}

export function addedDelay({ baseline }: Report, sample: Result | undefined) {
  if (
    sample &&
    sample.inputs > 0 &&
    Number.isFinite(sample.latency) &&
    sample.latency >= 0 &&
    baseline !== undefined &&
    Number.isFinite(baseline) &&
    baseline >= 0
  )
    return sample.latency - baseline
}

/** The gate in docs/map-renderer.md §1.3 is meaningful only on a
 * representative physical PC. Texture indexing has a separate correctness
 * check, and a failing one makes the speed run unsuitable for a decision. */
export function assess(report: Report): Outcome {
  const { opened, complete, quick, wasHidden, failure, refresh, wrongPixels } = report
  const pending = (reason: string): Outcome => ({ status: 'unverified', reason })
  if (!opened || failure || !complete) return pending('The measurement did not finish.')
  if (!report.webview) return pending('Repeat in the Frame Speed desktop program to measure the editor webview.')
  if (opened.debugBuild || quick || opened.objects !== 4000 || opened.triangles !== 4096000)
    return pending('Use the release program with its full run, 4,000 objects and 4,096,000 triangles.')
  if (!['DiscreteGpu', 'IntegratedGpu'].includes(opened.adapterType))
    return pending('Repeat on a physical graphics card.')
  if (wasHidden) return pending('Keep the window visible for the whole run.')
  if (report.lostFocus) return pending('Keep the window focused for the whole run.')
  if (!Number.isFinite(refresh) || refresh < minimumFps)
    return pending('The screen refresh sample was below 45 Hz. Repeat on a faster display.')
  if (wrongPixels !== 0) return pending('Check the result of the many-texture draw first.')
  const sample = production(report)
  if (
    !sample ||
    !(sample.elapsed >= 3000) ||
    !(sample.pictures > 0) ||
    !(sample.inputs > 0) ||
    !Number.isFinite(sample.fps) ||
    !Number.isFinite(sample.elapsed)
  )
    return pending('No complete 1080p orbit sample on the normal delivery path.')
  if (sample.fps < minimumFps)
    return { status: 'fail', reason: 'The 1080p orbit delivered fewer than 45 frames per second.' }
  const extra = addedDelay(report, sample)
  if (extra === undefined)
    return pending('The frame rate meets the target. A matching C# input timing is needed for the comparison.')
  if (extra > maximumAddedDelay)
    return { status: 'fail', reason: 'The median delay exceeded the C# result by more than 35 ms.' }
  return { status: 'pass', reason: 'The 1080p orbit delivered at least 45 fps with at most 35 ms of added delay.' }
}
