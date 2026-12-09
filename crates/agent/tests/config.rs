use fazbotage_agent::config::{Hotkey, HotkeyKey, load};

const SECRET: &str = "0123456789abcdef0123456789abcdef";

fn text(url: &str, extra: &str) -> String {
    format!("bot_url = \"{url}\"\nsecret = \"{SECRET}\"\n{extra}")
}

#[test]
fn loads_minimal_config_with_defaults() {
    let cfg = load(&text("ws://127.0.0.1:7878", "")).unwrap();
    assert_eq!(cfg.bot_url, "ws://127.0.0.1:7878");
    assert_eq!(
        cfg.killswitch_hotkey,
        Hotkey {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            key: HotkeyKey::F(12)
        }
    );
    assert_eq!(cfg.game_window_title, "FNaF World");
}

#[test]
fn rejects_short_secret() {
    let t = "bot_url = \"ws://127.0.0.1:7878\"\nsecret = \"short\"\n";
    assert!(load(t).is_err());
}

#[test]
fn rejects_non_loopback_bot_url() {
    assert!(load(&text("ws://192.168.1.5:7878", "")).is_err());
    assert!(load(&text("ws://example.com:7878", "")).is_err());
    assert!(load(&text("ws://127.0.0.1.example.com:7878", "")).is_err());
}

#[test]
fn accepts_loopback_names() {
    assert!(load(&text("ws://localhost:7878", "")).is_ok());
    assert!(load(&text("ws://[::1]:7878", "")).is_ok());
}

#[test]
fn rejects_non_websocket_scheme() {
    assert!(load(&text("http://127.0.0.1:7878", "")).is_err());
}

#[test]
fn parses_hotkey_with_spaces() {
    let cfg = load(&text(
        "ws://127.0.0.1:7878",
        "killswitch_hotkey = \"Ctrl + Alt + F12\"",
    ))
    .unwrap();
    assert_eq!(
        cfg.killswitch_hotkey,
        Hotkey::parse("Ctrl+Alt+F12").unwrap()
    );
}

#[test]
fn parses_hotkey_any_case_and_letter_key() {
    let hk = Hotkey::parse("shift+WIN+k").unwrap();
    assert!(hk.shift && hk.win && !hk.ctrl && !hk.alt);
    assert_eq!(hk.key, HotkeyKey::Char('K'));
}

#[test]
fn rejects_unknown_key() {
    assert!(Hotkey::parse("Ctrl+Banana").is_err());
    assert!(Hotkey::parse("Ctrl+F25").is_err());
    assert!(Hotkey::parse("Ctrl+Alt").is_err());
    assert!(Hotkey::parse("").is_err());
}

#[test]
fn rejects_unknown_field() {
    assert!(load(&text("ws://127.0.0.1:7878", "run_on_start = \"calc.exe\"")).is_err());
}
