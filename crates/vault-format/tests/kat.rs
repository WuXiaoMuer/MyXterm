//! Known-answer tests for every primitive the format uses. Argon2id runs both through the crate's allocating entry
//! point and through `hash_password_into_with_memory` with our own block buffer, which is how the format calls it;
//! XChaCha20-Poly1305 runs in place with a detached tag, as the format does.

use argon2::{Algorithm, Argon2, AssociatedData, Block, ParamsBuilder, Version};
use chacha20poly1305::{AeadInOut, KeyInit, XChaCha20Poly1305};
use unicode_normalization::UnicodeNormalization;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// RFC 9106 §5.3: Argon2id, version 0x13, m = 32 KiB, t = 3, p = 4, with secret and associated data.
#[test]
fn argon2id_rfc9106_vector() {
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .data(AssociatedData::new(&[0x04; 12]).expect("ad"))
        .output_len(32)
        .build()
        .expect("params");
    let argon = Argon2::new_with_secret(&[0x03; 8], Algorithm::Argon2id, Version::V0x13, params)
        .expect("argon2");
    let mut out = [0u8; 32];
    argon
        .hash_password_into(&[0x01; 32], &[0x02; 16], &mut out)
        .expect("hash");
    assert_eq!(
        out.to_vec(),
        hex(
            "0d 64 0d f5 8d 78 76 6c 08 c0 37 a3 4a 8b 53 c9 d0 1e f0 45 2d 75 b6 5e b5 25 20 e9 6b 01 e6 59"
        )
    );
}

const RFC9106_TAG: &str = "0d 64 0d f5 8d 78 76 6c 08 c0 37 a3 4a 8b 53 c9 d0 1e f0 45 2d 75 b6 5e b5 25 20 e9 6b 01 e6 59";

/// The same RFC 9106 vector (p = 4 lanes) through `hash_password_into_with_memory` and a caller-owned block buffer,
/// the path `kdf::derive` takes.
#[test]
fn argon2id_rfc9106_vector_with_own_memory() {
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .data(AssociatedData::new(&[0x04; 12]).expect("ad"))
        .output_len(32)
        .build()
        .expect("params");
    let blocks_len = params.block_count();
    let argon = Argon2::new_with_secret(&[0x03; 8], Algorithm::Argon2id, Version::V0x13, params)
        .expect("argon2");
    let mut blocks = vec![Block::new(); blocks_len];
    let mut out = [0u8; 32];
    argon
        .hash_password_into_with_memory(&[0x01; 32], &[0x02; 16], &mut out, &mut blocks[..])
        .expect("hash");
    assert_eq!(out.to_vec(), hex(RFC9106_TAG));
}

/// draft-irtf-cfrg-xchacha-03 §A.3.1: AEAD_XChaCha20_Poly1305, encrypted in place with a detached tag (as the
/// format does), then decrypted back; a flipped bit in ciphertext, tag or AAD is refused.
#[test]
fn xchacha20poly1305_draft_vector() {
    let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let aad = hex("50515253c0c1c2c3c4c5c6c7");
    let key: [u8; 32] = std::array::from_fn(|i| 0x80 + i as u8);
    let nonce: [u8; 24] = std::array::from_fn(|i| 0x40 + i as u8);
    let expected_ct = hex(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb\
         731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452\
         2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9\
         21f9664c97637da9768812f615c68b13b52e",
    );
    let expected_tag = hex("c0875924c1c7987947deafd8780acf49");

    let cipher = XChaCha20Poly1305::new((&key).into());
    let mut buf = plaintext.to_vec();
    let tag = cipher
        .encrypt_inout_detached((&nonce).into(), &aad, buf.as_mut_slice().into())
        .expect("encrypt");
    assert_eq!(buf, expected_ct);
    assert_eq!(tag.to_vec(), expected_tag);

    let mut back = buf.clone();
    cipher
        .decrypt_inout_detached((&nonce).into(), &aad, back.as_mut_slice().into(), &tag)
        .expect("decrypt");
    assert_eq!(back, plaintext);

    let mut bad = buf.clone();
    bad[0] ^= 1;
    assert!(
        cipher
            .decrypt_inout_detached((&nonce).into(), &aad, bad.as_mut_slice().into(), &tag)
            .is_err()
    );
    let mut bad_tag = tag;
    bad_tag[15] ^= 0x80;
    let mut b = buf.clone();
    assert!(
        cipher
            .decrypt_inout_detached((&nonce).into(), &aad, b.as_mut_slice().into(), &bad_tag)
            .is_err()
    );
    let mut bad_aad = aad.clone();
    bad_aad[0] ^= 1;
    let mut b = buf.clone();
    assert!(
        cipher
            .decrypt_inout_detached((&nonce).into(), &bad_aad, b.as_mut_slice().into(), &tag)
            .is_err()
    );
}

/// CRC-32 (IEEE 802.3, as zlib) check value.
#[test]
fn crc32_check_value() {
    assert_eq!(crc32fast::hash(b"123456789"), 0xcbf4_3926);
}

/// NFC composes a decomposed "é" and leaves composed text alone.
#[test]
fn nfc_normalisation() {
    let decomposed = "cafe\u{301}";
    let composed: String = decomposed.nfc().collect();
    assert_eq!(composed, "caf\u{e9}");
    assert_eq!(composed.as_bytes(), b"caf\xc3\xa9");
    assert_eq!("caf\u{e9}".nfc().collect::<String>(), "caf\u{e9}");
    // Already-NFC text is reported as such (the fast path that skips the normalising iterator).
    assert_eq!(
        unicode_normalization::is_nfc_quick("caf\u{e9}".chars()),
        unicode_normalization::IsNormalized::Yes
    );
    // Hangul jamo compose to one syllable.
    assert_eq!("\u{1100}\u{1161}".nfc().collect::<String>(), "\u{ac00}");
}

/// NFC of code points that are unassigned in one Unicode version can change in a later one, which would lock a user
/// out. Pin the Unicode version of the normaliser so an update is a deliberate change (re-check the vector, read the
/// Unicode stability notes) rather than a silent one.
#[test]
fn unicode_version_is_pinned() {
    assert_eq!(unicode_normalization::UNICODE_VERSION, (18, 0, 0));
}
