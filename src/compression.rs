// Nitro and Redux use LZ10, LZ11 and RLE30. The 24-bit
// decoded size excludes the four-byte header in these streams.
pub(crate) fn unpack(src: &[u8]) -> Option<Vec<u8>> {
    let (&kind, _) = src.split_first()?;
    let size = (u32::from_le_bytes(src.get(..4)?.try_into().ok()?) >> 8) as usize;
    if !matches!(kind, 0x10 | 0x11 | 0x30) || size == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    let mut stream = src[4..].iter().copied();
    while out.len() < size {
        let tag = stream.next()?;
        if kind == 0x30 {
            if tag < 128 {
                for _ in 0..=tag {
                    out.push(stream.next()?);
                }
            } else {
                out.resize(out.len() + usize::from(tag) - 125, stream.next()?);
            }
        } else {
            for bit in (0..8).rev() {
                if out.len() >= size {
                    break;
                }
                let hi = stream.next()?;
                if tag & (1 << bit) == 0 {
                    out.push(hi);
                } else {
                    let mut pair = usize::from(u16::from_be_bytes([hi, stream.next()?]));
                    let count = match (kind, hi >> 4) {
                        (0x10, n) => 3 + usize::from(n),
                        (0x11, 0) => {
                            pair = (pair << 8) | usize::from(stream.next()?);
                            17 + (pair >> 12)
                        }
                        (0x11, 1) => {
                            let low = u16::from_be_bytes([stream.next()?, stream.next()?]);
                            pair = ((pair & 0xfff) << 16) | usize::from(low);
                            273 + (pair >> 12)
                        }
                        (_, n) => 1 + usize::from(n),
                    };
                    if count > size - out.len() {
                        return None;
                    }
                    let distance = 1 + (pair & 0xfff);
                    // Back-references may overlap their own output.
                    for _ in 0..count {
                        out.push(out[out.len().checked_sub(distance)?]);
                    }
                }
            }
        }
    }
    (out.len() == size).then_some(out)
}
