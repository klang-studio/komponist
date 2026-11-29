//! VST3 string fields: fixed-size `char8` (C) and `char16` (UTF-16) arrays, and the bytes of
//! `char8` arrays such as a `TUID`.
//!
//! `char8` is C's `char`, whose signedness depends on the target: `i8` on x86_64 and Apple arm64,
//! `u8` on aarch64 Linux (#54). Bytes therefore go through [`char_byte`] and [`byte_char`], which
//! keep the bit pattern on every target, never through `as i8`/`as u8` or negative literals.

use std::ffi::c_char;

use vst3::Steinberg::TUID;

/// The byte a `char8` holds.
pub(crate) fn char_byte(c: c_char) -> u8 {
    let [byte] = c.to_ne_bytes();
    byte
}

/// `byte` as a `char8`.
pub(crate) fn byte_char(byte: u8) -> c_char {
    c_char::from_ne_bytes([byte])
}

/// A `TUID` with these bytes in memory order.
pub(crate) fn tuid(bytes: [u8; 16]) -> TUID {
    bytes.map(byte_char)
}

/// A NUL-terminated `char8` array as UTF-8 (lossy), cut at the first NUL.
pub(crate) fn c_chars(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars
        .iter()
        .map(|&c| char_byte(c))
        .take_while(|&byte| byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A NUL-terminated UTF-16 array (`String128`, `TChar`s) as a string (lossy).
pub(crate) fn utf16(chars: &[u16]) -> String {
    let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..end])
}

/// Writes `text` as NUL-terminated UTF-16 into `out`, truncated to fit.
pub(crate) fn write_utf16(text: &str, out: &mut [u16]) {
    let Some(room) = out.len().checked_sub(1) else {
        return;
    };
    let mut len = 0;
    for (slot, unit) in out[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
        len += 1;
    }
    // Do not end on the first half of a surrogate pair.
    if len > 0 && (0xD800..0xDC00).contains(&out[len - 1]) {
        len -= 1;
    }
    out[len] = 0;
}

/// Reads a NUL-terminated UTF-16 string from a raw pointer (at most `max` units).
///
/// # Safety
/// `ptr` is NULL or points to a NUL-terminated (or at least `max` long) UTF-16 string.
pub(crate) unsafe fn utf16_ptr(ptr: *const u16, max: usize) -> Vec<u16> {
    let mut units = Vec::new();
    if ptr.is_null() {
        return units;
    }
    for i in 0..max {
        // SAFETY: within the string (caller's contract).
        let unit = unsafe { *ptr.add(i) };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char8_bytes_round_trip_whatever_the_signedness_of_c_char() {
        for byte in 0..=u8::MAX {
            assert_eq!(char_byte(byte_char(byte)), byte);
        }
        assert_eq!(char_byte(byte_char(0xFF)), 0xFF);
        assert_eq!(
            tuid([0xFF; 16]).map(char_byte),
            [0xFF; 16],
            "an all-ones TUID (the old `[-1; 16]`)"
        );
        let cid = tuid(*b"kpTestSynth00001");
        assert_eq!(c_chars(&cid), "kpTestSynth00001");
        // `c_char` is either `i8` or `u8`: 0xFF is -1 or 255 then, the same bits.
        assert_eq!(byte_char(0xFF).to_ne_bytes(), [0xFF]);
    }

    #[test]
    fn char8_and_utf16_fields() {
        let mut field = [byte_char(0); 8];
        for (slot, &b) in field.iter_mut().zip(b"Fx|Delay") {
            *slot = byte_char(b);
        }
        assert_eq!(c_chars(&field), "Fx|Delay");
        field[2] = 0;
        assert_eq!(c_chars(&field), "Fx");
        // Bytes above 0x7F (negative where `c_char` is signed) keep their value.
        let field = [0xC3, 0xA4, 0x00].map(byte_char);
        assert_eq!(c_chars(&field), "ä");

        let mut wide = [0xFFFFu16; 6];
        write_utf16("Gäin", &mut wide);
        assert_eq!(utf16(&wide), "Gäin");
        write_utf16("abcdefgh", &mut wide);
        assert_eq!(utf16(&wide), "abcde");
        // A surrogate pair that does not fit is dropped whole.
        write_utf16("abcd🎹", &mut wide);
        assert_eq!(utf16(&wide), "abcd");
        write_utf16("x", &mut []);
        assert_eq!(utf16(&[0x41, 0x42]), "AB");

        let text: Vec<u16> = "Hi\0rest".encode_utf16().collect();
        assert_eq!(unsafe { utf16_ptr(text.as_ptr(), 10) }, [0x48, 0x69]);
        assert_eq!(unsafe { utf16_ptr(text.as_ptr(), 1) }, [0x48]);
        assert!(unsafe { utf16_ptr(std::ptr::null(), 4) }.is_empty());
    }
}
