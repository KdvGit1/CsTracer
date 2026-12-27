const DPAPI_PREFIX: &str = "dpapi:";
const PLAIN_PREFIX: &str = "plain:";

pub fn is_protected_secret(value: &str) -> bool {
    value.starts_with(DPAPI_PREFIX) || value.starts_with(PLAIN_PREFIX)
}

/// Encrypts `plain` using Windows DPAPI (`CryptProtectData`, CurrentUser scope)
/// and returns a `"dpapi:<base64>"` string. On non-Windows platforms returns `"plain:<base64>"`.
pub fn protect_secret(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }

    #[cfg(target_os = "windows")]
    {
        let encrypted = win32_dpapi_protect(plain.as_bytes())?;
        Ok(format!("{DPAPI_PREFIX}{}", base64_encode(&encrypted)))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(format!("{PLAIN_PREFIX}{}", base64_encode(plain.as_bytes())))
    }
}

/// Decrypts a `"dpapi:<base64>"` (or `"plain:<base64>"`) secret back into UTF-8 text.
pub fn unprotect_secret(stored: &str) -> Result<String, String> {
    if stored.is_empty() {
        return Ok(String::new());
    }

    if let Some(b64) = stored.strip_prefix(PLAIN_PREFIX) {
        let bytes = base64_decode(b64)?;
        return String::from_utf8(bytes)
            .map_err(|_| "Saklanan anahtar geçerli UTF-8 metni değil.".to_string());
    }

    if let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) {
        #[cfg(target_os = "windows")]
        {
            let cipher = base64_decode(b64)?;
            let plain_bytes = win32_dpapi_unprotect(&cipher)?;
            return String::from_utf8(plain_bytes)
                .map_err(|_| "Çözülen DPAPI verisi geçerli UTF-8 metni değil.".to_string());
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = b64;
            return Err(
                "DPAPI ile şifrelenmiş anahtar yalnız kaydedildiği Windows hesabında çözülebilir."
                    .to_string(),
            );
        }
    }

    Err("Saklanan anahtar biçimi tanınmadı.".to_string())
}

/// Convenience helper for loading legacy plaintext values alongside DPAPI-encrypted values.
pub fn unprotect_or_passthrough(stored: &str) -> Result<String, String> {
    if stored.is_empty() {
        return Ok(String::new());
    }
    if is_protected_secret(stored) {
        unprotect_secret(stored)
    } else {
        Ok(stored.to_string())
    }
}

#[cfg(target_os = "windows")]
fn win32_dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let len = u32::try_from(plain.len())
        .map_err(|_| "Şifrelenecek gizli anahtar çok uzun.".to_string())?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Windows DPAPI CryptProtectData başarısız oldu.".to_string());
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pbData as _);
        vec
    };
    Ok(result)
}

#[cfg(target_os = "windows")]
fn win32_dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let len = u32::try_from(cipher.len())
        .map_err(|_| "Şifreli DPAPI verisi çok uzun.".to_string())?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err(
            "Windows DPAPI anahtarı çözülemedi (farklı kullanıcı/bilgisayar veya bozuk veri)."
                .to_string(),
        );
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pbData as _);
        vec
    };
    Ok(result)
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if clean.len() % 4 != 0 {
        return Err("Geçersiz Base64 uzunluğu.".to_string());
    }

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, chunk) in clean.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == clean.len() / 4;
        let d0 = decode_b64_char(chunk[0])?;
        let d1 = decode_b64_char(chunk[1])?;
        let d2 = if chunk[2] == b'=' && is_last {
            None
        } else {
            Some(decode_b64_char(chunk[2])?)
        };
        let d3 = if chunk[3] == b'=' && is_last {
            None
        } else {
            Some(decode_b64_char(chunk[3])?)
        };

        if d2.is_none() && d3.is_some() {
            return Err("Geçersiz Base64 dolgu karakteri.".to_string());
        }

        let n0 = (d0 as u32) << 18;
        let n1 = (d1 as u32) << 12;
        let n2 = (d2.unwrap_or(0) as u32) << 6;
        let n3 = d3.unwrap_or(0) as u32;
        let val = n0 | n1 | n2 | n3;

        out.push(((val >> 16) & 0xFF) as u8);
        if d2.is_some() {
            out.push(((val >> 8) & 0xFF) as u8);
        }
        if d3.is_some() {
            out.push((val & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn decode_b64_char(b: u8) -> Result<u8, String> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err("Geçersiz Base64 karakteri.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip_matches_vectors() {
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_decode("Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(base64_decode("Zm9v").unwrap(), b"foo");
        assert_eq!(base64_decode("Zg==").unwrap(), b"f");
    }

    #[test]
    fn dpapi_round_trip_preserves_turkish_and_ascii_secrets() {
        let secret = "faceit_tok_9876_ğüşiöç_TRACER!";
        let protected = protect_secret(secret).unwrap();
        #[cfg(target_os = "windows")]
        assert!(protected.starts_with("dpapi:"));
        #[cfg(not(target_os = "windows"))]
        assert!(protected.starts_with("plain:"));

        assert_ne!(protected, secret);
        let restored = unprotect_secret(&protected).unwrap();
        assert_eq!(restored, secret);
        assert_eq!(protect_secret("").unwrap(), "");
        assert_eq!(unprotect_secret("").unwrap(), "");
    }
}
