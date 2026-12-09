use fazbotage_bot::config::load;

const BASE: &str = r#"
discord_token = "token"
guild_id = 1
feed_channel_id = 2
secret = "0123456789abcdef0123456789abcdef"
"#;

#[test]
fn loads_with_defaults() {
    let cfg = load(BASE).unwrap();
    assert_eq!(cfg.link_addr.to_string(), "127.0.0.1:7878");
    assert_eq!(cfg.global_cooldown_s, 10);
    assert_eq!(cfg.database_url, "sqlite://fazbotage.db");
}

#[test]
fn rejects_public_link_addr() {
    let text = format!("{BASE}link_addr = \"0.0.0.0:7878\"\n");
    assert!(load(&text).is_err());
}

#[test]
fn rejects_short_secret() {
    let text = BASE.replace("0123456789abcdef0123456789abcdef", "short");
    assert!(load(&text).is_err());
}

#[test]
fn rejects_unknown_field() {
    let text = format!("{BASE}shell = \"cmd.exe\"\n");
    assert!(load(&text).is_err());
}
