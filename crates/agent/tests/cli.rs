use fazbotage_agent::cli::{Command, parse_args};
use fazbotage_agent::effect::EffectFactory;
use fazbotage_agent::factory::RealFactory;
use fazbotage_protocol::effect::{EffectId, EffectRequest};

#[test]
fn sample_requests_are_valid() {
    for id in EffectId::all() {
        assert_eq!(EffectRequest::sample(*id).validate(), Ok(()), "{id}");
    }
}

#[test]
fn cli_parses_test_with_effect_name() {
    let cmd = parse_args(["fazbotage-agent", "test", "--effect", "tv_static"]).unwrap();
    let Command::Test { effect, config } = cmd else {
        panic!("expected the test command");
    };
    assert_eq!(effect, Some(EffectId::TvStatic));
    assert_eq!(config.to_string_lossy(), "config/agent.toml");
}

#[test]
fn cli_parses_test_without_effect() {
    let cmd = parse_args(["fazbotage-agent", "test", "--config", "x.toml"]).unwrap();
    assert!(matches!(cmd, Command::Test { effect: None, .. }));
}

#[test]
fn cli_rejects_unknown_effect() {
    assert!(parse_args(["fazbotage-agent", "test", "--effect", "rm_rf"]).is_err());
}

#[test]
fn cli_rejects_unknown_command() {
    assert!(parse_args(["fazbotage-agent", "exec", "calc.exe"]).is_err());
}

#[test]
fn factory_builds_each_effect_with_matching_id() {
    let f = RealFactory::new(None, "a.png".into(), "a.wav".into());
    for id in EffectId::all() {
        assert_eq!(f.build(&EffectRequest::sample(*id)).id(), *id);
    }
}

#[test]
fn cli_parses_run() {
    let cmd = parse_args(["fazbotage-agent", "run"]).unwrap();
    assert!(matches!(cmd, Command::Run { .. }));
}

#[test]
fn cli_parses_hash_with_exe() {
    let cmd = parse_args(["fazbotage-agent", "hash", "--exe", "game.exe"]).unwrap();
    let Command::Hash { exe, process } = cmd else {
        panic!("expected the hash command");
    };
    assert_eq!(exe.unwrap().to_string_lossy(), "game.exe");
    assert_eq!(process, "FNaF World.exe");
}

#[test]
fn hash_file_is_sha256_hex() {
    let dir = std::env::temp_dir().join(format!("fzb-hash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("abc.bin");
    std::fs::write(&p, b"abc").unwrap();
    let h = fazbotage_agent::memory::hash_file(&p).unwrap();
    assert_eq!(
        h,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_parses_run_no_obs() {
    let cmd = parse_args(["fazbotage-agent", "run", "--no-obs"]).unwrap();
    assert!(matches!(cmd, Command::Run { no_obs: true, .. }));
}
