use super::Tpf;
use sb_io::Writer;

/// Which of the sizes games put in the header for the texture data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSizeRule {
    LastEndMinusFirstStart,
    FileEndMinusFirstStart,
    FileEndMinusNamesEnd,
    SumOfSizes,
}

/// How a file was laid out where [`Tpf`] itself doesn't say: the padding around the texture data, which varies wildly
/// across games, and the meaning of the size in the header. Learned from the file, so that saving it changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TpfLayout {
    /// The gap before the first texture's data is padding to a multiple of this, or else `first_gap`.
    pub first_align: usize,
    pub first_gap: Option<Vec<u8>>,
    /// Padding that isn't zeroes.
    pub first_pad_bytes: Option<Vec<u8>>,
    /// Alignment of the data of the textures after the first.
    pub data_align: usize,
    /// The gap at the end of the file is padding to a multiple of this, or else `trailing`.
    pub trail_align: usize,
    pub trailing: Option<Vec<u8>>,
    pub trail_pad_bytes: Option<Vec<u8>>,
    pub size_rule: DataSizeRule,
}

/// Where a texture was read from.
pub(super) struct TextureSpan {
    pub data_offset: usize,
    pub stored_size: usize,
    pub name_offset: usize,
    pub name_end: usize,
}

impl TextureSpan {
    fn data_end(&self) -> usize {
        self.data_offset + self.stored_size
    }
}

fn padding(position: usize, align: usize) -> usize {
    (align - position % align) % align
}

fn find_alignment(fits: impl Fn(usize) -> bool) -> Option<usize> {
    (0..=12).map(|shift| 1 << shift).find(|&align| fits(align))
}

fn non_zero(bytes: &[u8]) -> Option<Vec<u8>> {
    bytes.iter().any(|&b| b != 0).then(|| bytes.to_vec())
}

fn write_padding(bw: &mut Writer, align: usize, original: Option<&[u8]>) {
    let count = padding(bw.position() as usize, align);
    match original {
        Some(original) if original.len() == count => bw.write_bytes(original),
        _ => bw.write_pattern(count, 0),
    }
}

impl TpfLayout {
    /// Finds the layout, and the padding before each texture's data that isn't zeroes. None for a file that isn't laid
    /// out the way they normally are; it gets the default layout when saved.
    pub(super) fn learn(
        data: &[u8],
        spans: &[TextureSpan],
        data_length: i32,
        entries_end: usize,
    ) -> Option<(Self, Vec<Option<Vec<u8>>>)> {
        // The names must come right after the entries, in texture order
        let mut names_end = entries_end;
        for span in spans {
            if span.name_offset != names_end {
                return None;
            }
            names_end = span.name_end;
        }

        // Then the data in texture order, not overlapping
        let stored: Vec<usize> = (0..spans.len()).filter(|&i| spans[i].stored_size > 0).collect();
        let pairs: Vec<(usize, usize)> = stored.windows(2).map(|w| (w[0], w[1])).collect();
        if pairs.iter().any(|&(previous, next)| spans[next].data_offset < spans[previous].data_end()) {
            return None;
        }
        let first = spans[*stored.first()?].data_offset;
        let last_end = spans[*stored.last()?].data_end();

        let gap = data.get(names_end..first)?;
        let first_align = find_alignment(|align| padding(names_end, align) == gap.len());
        let data_align = find_alignment(|align| {
            pairs.iter().all(|&(previous, next)| {
                let previous_end = spans[previous].data_end();
                spans[next].data_offset - previous_end == padding(previous_end, align)
            })
        })?;
        let mut pads_before = vec![None; spans.len()];
        for (previous, next) in pairs {
            pads_before[next] = non_zero(data.get(spans[previous].data_end()..spans[next].data_offset)?);
        }
        let trailing = data.get(last_end..)?;
        let trail_align = find_alignment(|align| padding(last_end, align) == trailing.len());

        let is_length = |length: usize| i64::from(data_length) == length as i64;
        let size_rule = if is_length(last_end - first) {
            DataSizeRule::LastEndMinusFirstStart
        } else if is_length(data.len() - first) {
            DataSizeRule::FileEndMinusFirstStart
        } else if is_length(data.len() - names_end) {
            DataSizeRule::FileEndMinusNamesEnd
        } else if is_length(spans.iter().map(|s| s.stored_size).sum()) {
            DataSizeRule::SumOfSizes
        } else {
            return None;
        };

        let layout = Self {
            first_align: first_align.unwrap_or(1),
            first_gap: first_align.is_none().then(|| gap.to_vec()),
            first_pad_bytes: first_align.and_then(|_| non_zero(gap)),
            data_align,
            trail_align: trail_align.unwrap_or(1),
            trailing: trail_align.is_none().then(|| trailing.to_vec()),
            trail_pad_bytes: trail_align.and_then(|_| non_zero(trailing)),
            size_rule,
        };
        Some((layout, pads_before))
    }

    /// Writes the textures' data after their names, and returns the size for the header.
    pub(super) fn write_data(&self, bw: &mut Writer, tpf: &Tpf) -> sb_io::Result<i64> {
        let names_end = bw.position();
        let mut first = None;
        let mut sizes = 0;
        for (i, texture) in tpf.textures.iter().enumerate() {
            if !texture.bytes.is_empty() {
                if first.is_some() {
                    write_padding(bw, self.data_align, texture.source.pad_before.as_deref());
                } else {
                    match &self.first_gap {
                        Some(gap) => bw.write_bytes(gap),
                        None => write_padding(bw, self.first_align, self.first_pad_bytes.as_deref()),
                    }
                    first = Some(bw.position());
                }
            }
            sizes += texture.write_data(bw, i)?;
        }

        let last_end = bw.position();
        let first = first.unwrap_or(last_end);
        match &self.trailing {
            Some(trailing) => bw.write_bytes(trailing),
            None => write_padding(bw, self.trail_align, self.trail_pad_bytes.as_deref()),
        }
        Ok(match self.size_rule {
            DataSizeRule::LastEndMinusFirstStart => last_end - first,
            DataSizeRule::FileEndMinusFirstStart => bw.position() - first,
            DataSizeRule::FileEndMinusNamesEnd => bw.position() - names_end,
            DataSizeRule::SumOfSizes => sizes,
        })
    }
}
