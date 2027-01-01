use super::*;

const SITE: &str = "https://a.example";

fn site() -> Source {
    Source::Site(SITE.into())
}

fn program() -> Source {
    Source::Program("node.exe".into())
}

fn later(from: Instant, seconds: u64) -> Instant {
    from + Duration::from_secs(seconds)
}

fn allowed(access: &Access, source: Source, origin: Option<&str>) -> String {
    let asked = access.ask("Tool", "", source).unwrap();
    accept_last(access);
    match access.follow(&asked.request, origin) {
        Some(Answer::Allowed { key, .. }) => key,
        other => panic!("{other:?}"),
    }
}

/// Always the same one.
fn master() -> FindMaster {
    Box::new(|| Some(Master::from_text(&"A".repeat(43)).unwrap()))
}

fn identities(access: &Access) -> Vec<String> {
    access.apps().into_iter().map(|app| app.identity).collect()
}

fn accept_last(access: &Access) {
    let number = access.waiting().last().unwrap().number;
    access.accept(number).unwrap();
}

#[test]
fn a_key_only_comes_with_the_agreement() {
    let access = Access::default();
    let asked = access.ask("Tool", "Shows the DPS", program()).unwrap();
    assert_eq!(access.follow(&asked.request, None), Some(Answer::Pending));
    assert_eq!(access.follow("other", None), None);
    assert_eq!(access.admits(&asked.request, None), None);
    let waiting = access.waiting().remove(0);
    assert_eq!((&waiting.code, waiting.code.len()), (&asked.code, CODE));

    access.accept(waiting.number).unwrap();
    assert!(access.waiting().is_empty());
    let Some(Answer::Allowed { key, .. }) = access.follow(&asked.request, None) else {
        panic!("not allowed");
    };
    // The first answer may have been lost.
    assert!(access.follow(&asked.request, None).is_some());
    let app = access.admits(&key, None).unwrap();
    assert_eq!(access.follow(&asked.request, None), None);
    assert_eq!(access.apps()[0].hash, app);
    access.revoke(&app);
    assert_eq!(access.admits(&key, None), None);
}

#[test]
fn the_key_of_a_site_only_works_there() {
    let access = Access::default();
    let key = allowed(&access, site(), Some(SITE));
    assert!(access.admits(&key, Some(SITE)).is_some());
    for other in [None, Some("null"), Some("https://b.example")] {
        assert_eq!(access.admits(&key, other), None, "{other:?}");
    }
    let asked = access.ask("Tool", "", site()).unwrap();
    assert_eq!(
        access.follow(&asked.request, Some("https://b.example")),
        None
    );
}

#[test]
fn a_page_without_an_address_is_no_source() {
    let source = |origin| Source::new(Some(origin), || None);
    assert_eq!(source("null"), None);
    assert_eq!(source("file://"), None);
    assert_eq!(source(SITE), Some(site()));
    assert_eq!(
        Source::new(None, || Some("node.exe".into())),
        Some(program())
    );
}

#[test]
fn a_refusal_buys_some_quiet() {
    let access = Access::default();
    let now = Instant::now();
    let ask = |source, now| access.ask_at("Tool", "", source, now);
    let asked = ask(program(), now).unwrap();
    access.refuse_at(access.waiting()[0].number, now);
    assert_eq!(access.follow(&asked.request, None), Some(Answer::Denied));
    // Another name would be too easy.
    let other = Source::Program("other.exe".into());
    let refused = ask(other.clone(), later(now, 60));
    assert_eq!(
        refused,
        Err(Refusal::TooMany(QUIET - Duration::from_secs(60)))
    );
    assert!(ask(site(), later(now, 60)).is_ok());
    assert!(ask(other, now + QUIET).is_ok());
}

#[test]
fn a_blocked_site_stays_so() {
    let access = Access::default();
    access.ask("Tool", "", site()).unwrap();
    access.block(access.waiting()[0].number);
    assert_eq!(access.ask("Tool", "", site()), Err(Refusal::Blocked));
    access.unblock(SITE);
    assert!(access.ask("Tool", "", site()).is_ok());
}

#[test]
fn few_requests_wait_at_once() {
    let access = Access::default();
    let now = Instant::now();
    let ask = |source, now| access.ask_at("Tool", "", source, now);
    let site = |n: usize| Source::Site(format!("https://{n}.example"));
    let first = ask(site(0), now).unwrap();
    // The page was loaded again.
    let second = ask(site(0), now).unwrap();
    assert_eq!(
        access.follow_at(&first.request, Some("https://0.example"), now),
        None
    );
    for n in 1..MAX_WAITING {
        ask(site(n), now).unwrap();
    }
    assert!(matches!(ask(site(9), now), Err(Refusal::TooMany(_))));
    // Those that no longer look are gone.
    let look = |now| access.follow_at(&second.request, Some("https://0.example"), now);
    assert!(look(later(now, 60)).is_some());
    assert!(ask(site(9), later(now, 100)).is_ok());
    assert_eq!(access.waiting().len(), 2);
    // Even one that looks does not wait for ever.
    for seconds in (100..600).step_by(60) {
        assert!(look(later(now, seconds)).is_some());
    }
    assert!(look(now + EXPIRES).is_none());
}

#[test]
fn an_answer_only_counts_for_the_request_on_screen() {
    let access = Access::default();
    access.ask("Tool", "", site()).unwrap();
    let shown = access.waiting()[0].number;
    let asked = access.ask("Tool", "", site()).unwrap();
    access.accept(shown).unwrap();
    assert!(access.apps().is_empty());
    assert_eq!(
        access.follow(&asked.request, Some(SITE)),
        Some(Answer::Pending)
    );
}

#[test]
fn texts_cannot_deceive() {
    assert_eq!(clean(" a\n\u{202e}b\u{200b}  c ", 9), "a b c");
    assert_eq!(clean("abcdef", 4), "abc…");
    let access = Access::default();
    assert_eq!(access.ask("\u{200b}", "", site()), Err(Refusal::NoName));
}

#[test]
fn accepted_tools_are_kept_without_their_key() {
    let folder = std::env::temp_dir().join(format!("aaru-access-{}", std::process::id()));
    let path = folder.join("access.toml");
    let access = Access::open(Some(path.clone()), master());
    let page = allowed(&access, site(), Some(SITE));
    let script = allowed(&access, program(), None);
    access
        .ask("Tool", "", Source::Site("https://b.example".into()))
        .unwrap();
    access.block(access.waiting()[0].number);
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains(&page) && !saved.contains(&script));

    let again = Access::open(Some(path), master());
    assert_eq!(again.apps(), access.apps());
    assert_eq!(again.blocked(), ["https://b.example"]);
    assert!(again.admits(&page, Some(SITE)).is_some());
    assert!(again.admits(&script, None).is_some());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn proves_that_it_is_the_same_aaru() {
    let challenge = "0123456789abcdef";
    let access = Access::open(None, master());
    allowed(&access, site(), Some(SITE));
    let identity = identities(&access).remove(0);
    let signature = access.prove(&identity, challenge, Some(SITE)).unwrap();
    assert!(identity::is_signed(&identity, challenge, &signature));
    assert!(!identity::is_signed(
        &identity,
        "fedcba9876543210",
        &signature
    ));
    assert_eq!(access.prove(&identity, challenge, None), None);
    assert_eq!(access.prove("", challenge, Some(SITE)), None);

    // Accepted again after losing its access.
    access.revoke(&access.apps()[0].hash);
    assert_eq!(access.prove(&identity, challenge, Some(SITE)), None);
    allowed(&access, site(), Some(SITE));
    assert_eq!(identities(&access), [identity.as_str()]);

    // Another tool, then another Aaru.
    allowed(&access, program(), None);
    assert_ne!(identities(&access)[1], identity);
    let other = Access::open(None, Box::new(|| Master::new().ok()));
    allowed(&other, site(), Some(SITE));
    assert_ne!(identities(&other)[0], identity);
}

#[test]
fn a_lost_secret_proves_nothing() {
    let access = Access::open(None, Box::new(|| Master::new().ok()));
    allowed(&access, program(), None);
    let identity = identities(&access).remove(0);
    assert_eq!(access.prove(&identity, "0123456789abcdef", None), None);

    let without = Access::default();
    allowed(&without, program(), None);
    assert_eq!(identities(&without), [""]);
}

#[test]
fn only_signs_challenges() {
    assert!(identity::is_challenge("abcDEF-_01234567"));
    for wrong in ["short", "with a space in it", &"a".repeat(129)] {
        assert!(!identity::is_challenge(wrong), "{wrong}");
    }
}
