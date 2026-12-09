use fazbotage_bot::db;
use fazbotage_bot::economy::income::{VoiceMember, earners};
use fazbotage_bot::economy::wallet::{credit, ledger, user};

fn m(user: &str, channel: &str, bot: bool) -> VoiceMember {
    VoiceMember {
        user_id: user.into(),
        channel_id: channel.into(),
        is_bot: bot,
    }
}

fn members() -> Vec<VoiceMember> {
    vec![
        m("streamer", "vc1", false),
        m("alice", "vc1", false),
        m("bob", "vc2", false),
        m("botty", "vc1", true),
    ]
}

#[test]
fn same_channel_users_earn() {
    assert_eq!(
        earners("streamer", true, Some("vc1"), &members()),
        vec!["alice".to_string()]
    );
}

#[test]
fn other_channel_users_do_not_earn() {
    assert!(!earners("streamer", true, Some("vc1"), &members()).contains(&"bob".to_string()));
}

#[test]
fn bots_and_streamer_do_not_earn() {
    let e = earners("streamer", true, Some("vc1"), &members());
    assert!(!e.contains(&"botty".to_string()));
    assert!(!e.contains(&"streamer".to_string()));
}

#[test]
fn no_stream_no_income() {
    assert!(earners("streamer", false, Some("vc1"), &members()).is_empty());
    assert!(earners("streamer", true, None, &members()).is_empty());
}

#[tokio::test]
async fn credit_writes_balance_and_ledger_rows() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    let ids = vec!["a".to_string(), "b".to_string()];
    credit(&pool, &ids, 10, "watch", 1).await.unwrap();
    credit(&pool, &ids[..1], 10, "watch", 2).await.unwrap();
    let a = user(&pool, "a").await.unwrap();
    assert_eq!((a.balance, a.earned), (20, 20));
    assert_eq!(user(&pool, "b").await.unwrap().balance, 10);
    assert_eq!(ledger(&pool, "a").await.unwrap().len(), 2);
}

#[tokio::test]
async fn unknown_user_has_zero_balance() {
    let pool = db::open("sqlite::memory:").await.unwrap();
    assert_eq!(user(&pool, "nobody").await.unwrap().balance, 0);
}
