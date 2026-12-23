use sb_io::{encoding, Error, Reader, Result, Vector3, Writer};

/// Checks the magic, and sets the reader's byte order.
///
/// FaceGen files carry no byte order mark, so it is taken from a small count at the offset: read as little-endian, it
/// must be a sane size. An empty big-endian file is therefore taken for a little-endian one, as in C#.
pub(crate) fn read_start(br: &mut Reader, magic: &str, offset: i64) -> Result<bool> {
    br.assert_ascii(&[magic])?;
    br.big_endian = false;
    let count = br.get_i32(offset)?;
    br.big_endian = !(0..=10_000_000).contains(&count);
    Ok(br.big_endian)
}

pub(crate) fn has_start(br: &mut Reader, magic: &str, size: i64) -> Result<bool> {
    Ok(br.length() >= size && br.get_ascii_len(0, 8)? == magic)
}

/// A count or length from a file, which can't be negative.
pub(crate) fn count(value: impl Into<i64>) -> Result<usize> {
    let value = value.into();
    usize::try_from(value).map_err(|_| Error::invalid_data(format!("Invalid count: {value}")))
}

/// The number of values that several counts from a file make together.
pub(crate) fn product(counts: &[i32]) -> Result<usize> {
    let product = counts.iter().map(|&n| i128::from(n)).product::<i128>();
    let small = i32::try_from(product);
    count(small.map_err(|_| Error::invalid_data(format!("The counts {counts:?} are too large together: {product}")))?)
}

pub(crate) fn len32<T>(list: &[T]) -> Result<i32> {
    i32::try_from(list.len()).map_err(|_| Error::invalid_operation("A list is too long for the format."))
}

/// The files store their lists without a length of their own, so one of the wrong size would make a file that is read
/// wrongly.
pub(crate) fn check_length<T>(what: &str, expected: i64, list: &[T]) -> Result<()> {
    if usize::try_from(expected).is_ok_and(|expected| expected == list.len()) {
        return Ok(());
    }
    Err(Error::invalid_operation(format!("{what}: expected {expected}, found {}.", list.len())))
}

/// A string after its length, which may include a terminator. What follows a terminator is lost.
pub(crate) fn read_label(br: &mut Reader) -> Result<String> {
    let length = count(br.read_i32()?)?;
    let mut label = br.read_ascii_len(length)?;
    label.truncate(label.find('\0').unwrap_or(length));
    Ok(label)
}

pub(crate) fn write_label(bw: &mut Writer, label: &str, terminated: bool) -> Result<()> {
    bw.write_i32(len32(&encoding::encode_ascii(label))?.saturating_add(terminated.into()));
    bw.write_ascii(label, terminated);
    Ok(())
}

/// The delta of a vertex, of values stored as X, Y and Z for each.
pub(crate) fn delta(deltas: &[i16], vertex: usize, scale: f32) -> Option<Vector3> {
    let &[x, y, z] = deltas.as_chunks().0.get(vertex)?;
    Some(Vector3::new(f32::from(x) * scale, f32::from(y) * scale, f32::from(z) * scale))
}
