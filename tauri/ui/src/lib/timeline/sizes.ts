/** The C# program's sizes in rem: its pixels at UI scale 1, where a rem is 14 pixels. */
const px = (pixels: number) => pixels / 14

export const RULER = px(24)
/** Beside the track on both sides, so that a mark on the first or last frame is seen whole. */
export const MARGIN = px(6)
/** A bar is dragged by its end this far inside of it and outside. */
export const EDGE = px(5)
/** A mark is hit this far around it. */
export const AROUND = px(3)
export const PIN = px(8)
export const LEAST_BAR = px(3)
export const MARK = px(4)
export const INDENT = px(12)
/** The arrow that folds a row. */
export const FOLD = px(14)
/** Between the labels of the ruler. */
export const LABELS = px(42)
/** Between the lines behind the rows. */
export const LINES = px(4)
/** Near the edge of the track, a drag moves the view. */
export const EDGE_RUN = px(28)

/** In pixels, as in the kit's drag: the pointer doesn't get less steady with a larger UI. */
export const THRESHOLD = 4
