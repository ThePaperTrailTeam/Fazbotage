use fazbotage_agent::memory::MemError;
use fazbotage_agent::memory::attach::Attacher;
use fazbotage_agent::memory::fake::FakeMemory;

#[test]
fn attacher_attaches_on_first_poll() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    assert!(a.poll(|| Some(FakeMemory::new("h"))).is_some());
    assert!(a.is_attached());
}

#[test]
fn attacher_stays_detached_without_process() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    assert!(a.poll(|| None).is_none());
    assert!(!a.is_attached());
}

#[test]
fn attacher_drops_handle_on_process_gone() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    a.poll(|| Some(FakeMemory::new("h")));
    a.report(&MemError::ProcessGone);
    assert!(!a.is_attached());
}

#[test]
fn attacher_keeps_handle_on_other_errors() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    a.poll(|| Some(FakeMemory::new("h")));
    a.report(&MemError::BadPointer(0x10));
    assert!(a.is_attached());
}

#[test]
fn attacher_reattaches_on_next_poll() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    a.poll(|| Some(FakeMemory::new("old")));
    a.report(&MemError::ProcessGone);
    let m = a.poll(|| Some(FakeMemory::new("new"))).unwrap();
    use fazbotage_agent::memory::Memory;
    assert_eq!(m.exe_hash().unwrap(), "new");
}

#[test]
fn attacher_does_not_call_find_while_attached() {
    let mut a: Attacher<FakeMemory> = Attacher::new();
    a.poll(|| Some(FakeMemory::new("h")));
    assert!(a.poll(|| panic!("find must not run")).is_some());
}
