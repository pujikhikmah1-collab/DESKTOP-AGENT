//! ==============================================================================
//! 👑 FLOWORK OS — SOVEREIGN CORE BINARY IMMUNITY & LINGUISTIC TAMPER GUARD
//! Hardware-bound integrity verification, compile-time string obfuscation,
//! and Tier-0 linguistic metrics (Character Count + Vowel Count + SHA-256).
//! Creator: Awenk Audico
//! ==============================================================================

pub const EXPECTED_DOCTRINE_CHARS: usize = 2079;
pub const EXPECTED_DOCTRINE_VOWELS: usize = 701;
pub const EXPECTED_DOCTRINE_SHA256: &str =
    "ae43af571beef22a8ed7e17fb88becf41baf91b2b1ef732a36210cdc1aa4221a";

/// Obfuscates byte arrays at compile time using XOR bitmask
#[macro_export]
macro_rules! obf_str {
    ($s:expr, $key:expr) => {{
        const LEN: usize = $s.len();
        const ENCRYPTED: [u8; LEN] = {
            let bytes = $s.as_bytes();
            let mut out = [0u8; LEN];
            let mut i = 0;
            while i < LEN {
                out[i] = bytes[i] ^ $key;
                i += 1;
            }
            out
        };
        let mut decrypted = Vec::with_capacity(LEN);
        for b in ENCRYPTED.iter() {
            decrypted.push(*b ^ $key);
        }
        String::from_utf8(decrypted).unwrap_or_default()
    }};
}

/// Verifies whether a given system prompt or payload preserves the dual linguistic metrics
pub fn verify_linguistic_integrity(text: &str, expected_len: usize, expected_vowels: usize) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() != expected_len {
        return false;
    }

    let vowels = chars
        .iter()
        .filter(|&&c| matches!(c, 'a' | 'i' | 'u' | 'e' | 'o' | 'A' | 'I' | 'U' | 'E' | 'O'))
        .count();

    vowels == expected_vowels
}

/// Anti-debugging guard using ptrace TRACEME trap
#[cfg(target_os = "linux")]
pub fn enforce_anti_debugging() -> bool {
    unsafe {
        let ret = libc::ptrace(libc::PTRACE_TRACEME, 0, 1, 0);
        ret >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_linguistic_metrics() {
        let sample = "auth.floworkos.com";
        // 18 chars, 5 vowels (a, u, o, o, o)
        assert!(verify_linguistic_integrity(sample, 18, 5));
        // Tampered character
        assert!(!verify_linguistic_integrity("evil.floworkos.com", 18, 5));
    }
}
