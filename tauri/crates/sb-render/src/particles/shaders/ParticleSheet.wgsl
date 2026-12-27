// The frames of a texture that has many of them, side by side in rows

struct sheetCell {
    // Its column and row
    cell: vec2<f32>,
    // How many of both there are
    grid: vec2<f32>,
}

fn SheetCell(frame: f32, columns: u32, total: u32) -> sheetCell {
    if total <= 1u {
        return sheetCell(vec2<f32>(0.0), vec2<f32>(1.0));
    }
    let number = u32(max(frame, 0.0) % f32(total));
    let rows = (total + columns - 1u) / columns;
    return sheetCell(vec2<f32>(f32(number % columns), f32(number / columns)), vec2<f32>(f32(columns), f32(rows)));
}
