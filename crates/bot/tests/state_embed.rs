use fazbotage_bot::state_embed::{hp_bar, render_state};
use fazbotage_protocol::state::{Enemy, GameState, Mode, PartyMember};

fn battle() -> GameState {
    GameState {
        attached: true,
        build: Some("Steam".into()),
        mode: Mode::Battle,
        stable: true,
        party: vec![
            PartyMember {
                id: 3,
                hp: 40,
                max_hp: 100,
            },
            PartyMember {
                id: 9,
                hp: 0,
                max_hp: 80,
            },
        ],
        enemies: vec![Enemy {
            hp: 150,
            max_hp: 300,
        }],
        battles_won: Some(4),
        shields: 2,
        ..GameState::default()
    }
}

#[test]
fn battle_state_shows_party_and_enemies() {
    let e = render_state(&battle());
    assert_eq!(e.title, "In battle");
    let party = e
        .fields
        .iter()
        .find(|f| f.0 == "Party")
        .expect("party field");
    assert!(party.1.contains("40/100"));
    assert!(party.1.contains("0/80"));
    let enemies = e
        .fields
        .iter()
        .find(|f| f.0 == "Enemies")
        .expect("enemies field");
    assert!(enemies.1.contains("150/300"));
    assert!(e.fields.iter().any(|f| f.0 == "Shields" && f.1 == "2"));
}

#[test]
fn hp_bar_rounds_down() {
    assert_eq!(hp_bar(15, 100), "#.........");
    assert_eq!(hp_bar(100, 100), "##########");
    assert_eq!(hp_bar(0, 100), "..........");
}

#[test]
fn zero_max_hp_does_not_divide_by_zero() {
    assert_eq!(hp_bar(5, 0), "..........");
}

#[test]
fn hp_above_max_is_a_full_bar() {
    assert_eq!(hp_bar(150, 100), "##########");
}

#[test]
fn not_attached_shows_hint() {
    let e = render_state(&GameState::default());
    assert_eq!(e.title, "Game not attached");
    assert!(e.description.contains("FNaF World"));
}

#[test]
fn attached_without_table_says_so() {
    let s = GameState {
        attached: true,
        ..GameState::default()
    };
    let e = render_state(&s);
    assert!(e.description.contains("address"));
}

#[test]
fn transition_shows_loading() {
    let s = GameState {
        attached: true,
        build: Some("x".into()),
        mode: Mode::Transition,
        ..GameState::default()
    };
    assert_eq!(render_state(&s).title, "Loading");
}
