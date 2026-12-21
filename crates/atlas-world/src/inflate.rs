//! Gzip inflation for world tiles. A server may already have decoded a gzip-encoded response,
//! so bytes without the gzip magic pass through unchanged.

/// The member's flags (RFC 1952).
const FEXTRA: u8 = 4;
const FNAME: u8 = 8;
const FCOMMENT: u8 = 16;
const FHCRC: u8 = 2;

/// Whether `bytes` start a gzip member.
pub fn is_gzip(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b
}

/// The inflated bytes of a gzip member, or `bytes` themselves when they are not gzipped.
pub fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !is_gzip(bytes) {
        return Ok(bytes.to_vec());
    }
    let start = deflate_start(bytes).ok_or("truncated gzip header")?;
    miniz_oxide::inflate::decompress_to_vec(&bytes[start..]).map_err(|e| format!("inflate: {e:?}"))
}

/// Where the deflate stream starts, past the header and its optional fields.
fn deflate_start(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 10 || bytes[2] != 8 {
        return None;
    }
    let flags = bytes[3];
    let mut at = 10;
    if flags & FEXTRA != 0 {
        let len = usize::from(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        at += 2 + len;
    }
    for flag in [FNAME, FCOMMENT] {
        if flags & flag != 0 {
            at += bytes.get(at..)?.iter().position(|&b| b == 0)? + 1;
        }
    }
    if flags & FHCRC != 0 {
        at += 2;
    }
    (at <= bytes.len()).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gzip(data: &[u8], name: Option<&str>) -> Vec<u8> {
        let mut out = vec![
            0x1f,
            0x8b,
            8,
            if name.is_some() { FNAME } else { 0 },
            0,
            0,
            0,
            0,
            0,
            3,
        ];
        if let Some(name) = name {
            out.extend(name.as_bytes());
            out.push(0);
        }
        out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
        out.extend([0; 8]);
        out
    }

    #[test]
    fn inflates_gzip_and_passes_plain_bytes() {
        let data = b"LWLD tiles tiles tiles tiles".repeat(20);
        assert_eq!(gunzip(&gzip(&data, None)).unwrap(), data);
        assert_eq!(gunzip(&gzip(&data, Some("0_0.bin"))).unwrap(), data);
        assert_eq!(gunzip(&data).unwrap(), data);
        assert!(gunzip(&[0x1f, 0x8b, 8]).is_err());
    }
}
