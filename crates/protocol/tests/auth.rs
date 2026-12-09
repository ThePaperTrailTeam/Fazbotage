use fazbotage_protocol::auth::*;

fn secret(byte: u8) -> Secret {
    Secret::new(vec![byte; 32]).unwrap()
}

#[test]
fn short_secret_is_rejected() {
    assert!(Secret::new(vec![1; 31]).is_err());
    assert!(Secret::new(vec![1; 32]).is_ok());
}

#[test]
fn secret_from_text_uses_its_bytes() {
    assert!(Secret::from_text("short").is_err());
    assert!(Secret::from_text(&"x".repeat(32)).is_ok());
}

#[test]
fn sign_then_verify_is_true() {
    let s = secret(7);
    let nonce = new_nonce();
    let mac = sign(&s, &nonce);
    assert!(verify(&s, &nonce, &mac));
}

#[test]
fn wrong_secret_fails() {
    let nonce = new_nonce();
    let mac = sign(&secret(7), &nonce);
    assert!(!verify(&secret(8), &nonce, &mac));
}

#[test]
fn other_nonce_fails() {
    let s = secret(7);
    let mac = sign(&s, &new_nonce());
    assert!(!verify(&s, &new_nonce(), &mac));
}

#[test]
fn bad_hex_fails() {
    let s = secret(7);
    assert!(!verify(&s, "abc", "zz"));
    assert!(!verify(&s, "abc", ""));
}

#[test]
fn nonces_differ_and_are_64_hex_chars() {
    let a = new_nonce();
    let b = new_nonce();
    assert_ne!(a, b);
    assert_eq!(a.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn secret_debug_hides_bytes() {
    let text = format!("{:?}", secret(65));
    assert!(!text.contains("65"));
    assert!(!text.contains('A'));
}
