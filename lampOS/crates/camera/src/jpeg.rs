/// A JPEG's width and height from its frame header (a SOF segment), looked
/// for up to the start of its scan; none without one or with no pixels.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2usize;
    // Segments: marker, length, contents.
    while let Some(&[0xff, marker, high, low]) = jpeg.get(at..at + 4) {
        // A frame header is SOF0 to SOF15, but for DHT, JPG and DAC: its
        // precision, then its height and width.
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let &[height_high, height_low, width_high, width_low] = jpeg.get(at + 5..at + 9)?
            else {
                return None;
            };
            let height = u32::from(u16::from_be_bytes([height_high, height_low]));
            let width = u32::from(u16::from_be_bytes([width_high, width_low]));
            return (width > 0 && height > 0).then_some((width, height));
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    None
}

/// A Pi MJPEG picture must have bounded segments, a complete frame
/// header and a nonempty scan before EOI. This validates framing only,
/// without decoding pixels or changing the UVC header-only lookup.
#[cfg(unix)]
pub(crate) fn mjpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let size = jpeg_size(jpeg)?;
    let mut rest = jpeg.get(2..)?;
    let mut components = None;
    let mut scanned = false;
    loop {
        rest = rest.strip_prefix(&[0xff])?;
        while rest.first() == Some(&0xff) {
            rest = &rest[1..];
        }
        let (&marker, tail) = rest.split_first()?;
        if marker == 0xd9 {
            return (scanned && tail.is_empty()).then_some(size);
        }
        if matches!(marker, 0 | 1 | 0xd0..=0xd8) {
            return None;
        }
        let length = usize::from(u16::from_be_bytes(tail.get(..2)?.try_into().ok()?));
        let segment = tail.get(2..length)?;
        rest = tail.get(length..)?;
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let count = usize::from(*segment.get(5)?);
            if count == 0 || segment.len() != 6 + 3 * count || components.is_some() {
                return None;
            }
            components = Some(count);
        }
        if marker == 0xda {
            let count = usize::from(*segment.first()?);
            if count == 0 || count > components? || segment.len() != 4 + 2 * count {
                return None;
            }
            // FF 00 is escaped data. Restart markers alone aren't a scan.
            let mut payload = false;
            loop {
                let at = rest.iter().position(|&b| b == 0xff)?;
                payload |= at != 0;
                rest = &rest[at..];
                match rest.get(1)? {
                    0 => payload = true,
                    0xd0..=0xd7 => (),
                    _ => break,
                }
                rest = &rest[2..];
            }
            if !payload {
                return None;
            }
            scanned = true;
        }
    }
}
