//! The name of a device, which the conflict backups it writes hold (ADR 113): six hex digits
//! of an HMAC-SHA256 of the id the OS gives the device. The id itself never goes to a file,
//! as a file goes to the cloud storage.

use sha2::{Digest, Sha256};

/// The key of the HMAC, the same on every OS. It is no secret: it only makes the hash of an
/// id one of this app, as machine-id(5) asks of a program that uses the id.
const KEY: [u8; 16] = [
    0x6b, 0x0c, 0x8c, 0x77, 0xaa, 0x10, 0x4b, 0xad, 0xc9, 0x88, 0xa0, 0x63, 0x9e, 0xa7, 0xaf, 0x04,
];

/// How many hex digits of the hash the name has
const LENGTH: usize = 6;

/// The name of a device made from the id the OS gives it. The same id gives the same name.
pub fn from_device_id(id: &str) -> String {
    name_of(id.as_bytes())
}

/// The first digits of the HMAC of `what`
fn name_of(what: &[u8]) -> String {
    let hash = hmac_sha256(&KEY, what);
    let mut name = hex::encode(hash);
    name.truncate(LENGTH);
    name
}

/// The name of a device whose id cannot be read, made from the time and random bits. It
/// is made once and kept (ADR 113, decision 3), so another one later is no other device.
pub fn from_time_and_chance(millis: i64, chance: u64) -> String {
    name_of(&[millis.to_be_bytes(), chance.to_be_bytes()].concat())
}

/// HMAC-SHA256 (RFC 2104) for a key no longer than a block, as the key of this app is.
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut padded = [0u8; BLOCK];
    padded[..key.len()].copy_from_slice(key);
    let inner = Sha256::new()
        .chain_update(padded.map(|b| b ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(padded.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 端末名は、端末のidをアプリ固有の鍵のHMAC-SHA256にした16進数の先頭6文字である。
    #[test]
    fn the_name_of_a_device_is_six_hex_digits_of_the_hmac_of_its_id() {
        assert_eq!(from_device_id("0123456789abcdef0123456789abcdef"), "deab9d");
        assert_eq!(from_device_id("another-id"), "5ebaa0");
    }

    // HMAC-SHA256は、RFC 4231の例1と同じ値を返す。
    #[test]
    fn the_hmac_is_that_of_the_first_example_of_rfc_4231() {
        let hash = hmac_sha256(&[0x0b; 20], b"Hi There");

        assert_eq!(
            hex::encode(hash),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    fn is_a_name(name: &str) -> bool {
        name.len() == 6
            && name
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    // idを読めない端末の端末名は、時刻と乱数から作った6文字の16進数で、乱数が違えば同じ時刻でも違う。
    #[test]
    fn a_device_without_an_id_is_named_by_the_time_and_chance() {
        let one = from_time_and_chance(1_700_000_000_000, 1);
        let other = from_time_and_chance(1_700_000_000_000, 2);

        assert!(is_a_name(&one), "{one}");
        assert!(is_a_name(&other), "{other}");
        assert_ne!(one, other);
    }
}
