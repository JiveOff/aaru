use super::*;

fn file(list: Value) -> String {
    json!({
        "info": { "version": "v4.0" },
        "hk4e": [{ "uid": 700_000_001, "timezone": 1, "list": list }],
    })
    .to_string()
}

#[test]
fn finds_items_by_any_spelling() {
    assert_eq!(item("Kamisato Ayaka"), Some(10000002));
    assert_eq!(item("kamisato_ayaka"), Some(10000002));
    assert_eq!(item("primordial_jade_winged-spear"), Some(13505));
    // Two other weapons carry the same name in the game data.
    assert_eq!(item("Primordial Jade Cutter"), Some(11505));
    assert_eq!(item("nobody"), None);
}

#[test]
fn what_is_exported_can_be_imported() {
    let list = json!([
        { "uigf_gacha_type": "301", "gacha_type": "400", "item_id": "10000002",
          "time": "2024-01-02 03:04:05", "rank_type": "5", "id": "1704164640000000002" },
        // Without the optional fields.
        { "uigf_gacha_type": "302", "gacha_type": "302", "item_id": "11301",
          "time": "2024-01-02 03:04:06", "id": "1704164640000000003" },
    ]);
    let mut history = History {
        timezone: 1,
        ..History::default()
    };
    assert!(read(&file(json!([]))).is_err());
    for account in read(&file(list)).unwrap() {
        history.merge(account.wishes);
    }
    let (text, left_out) = uigf(700_000_001, &history, 0);
    assert_eq!(left_out, 0);
    let again = read(&text).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].wishes, history.wishes);
    assert_eq!((again[0].uid, again[0].timezone), (700_000_001, 1));
    let written: Value = serde_json::from_str(&text).unwrap();
    let first = &written["hk4e"][0]["list"][0];
    assert_eq!(first["uigf_gacha_type"], "301");
    assert_eq!(first["gacha_type"], "400");
    assert_eq!(first["item_type"], "Character");
    assert_eq!(first["name"], "Kamisato Ayaka");
    assert_eq!(written["hk4e"][0]["list"][1]["rank_type"], "3");
}

#[test]
fn a_csv_has_what_other_tools_can_count() {
    let wish = |second: u64, gacha: u16, item: u64| Wish {
        id: 1_704_164_640_000_000_000 + second,
        gacha,
        time: NaiveDateTime::parse_from_str(&format!("2024-01-02 03:04:{second:02}"), TIME)
            .unwrap(),
        stars: stars(item).unwrap_or(5),
        item,
        name: String::new(),
        pity: None,
        live: false,
        radiance: None,
    };
    let mut wishes = vec![
        wish(1, 301, 11301),
        wish(2, 302, 11501),
        wish(3, 400, 10000002),
        wish(4, 301, 0),
        wish(5, 301, 11301),
    ];
    wishes[4].live = true;
    let history = History {
        timezone: 1,
        wishes,
        read_at: None,
    };
    let (text, left_out) = csv(&history);
    assert_eq!(left_out, 2);
    let lines: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(
        lines,
        [
            "Character Event;1;Cool Steel;Weapon;3;2024-01-02 03:04:01;",
            "Weapon Event;1;Aquila Favonia;Weapon;5;2024-01-02 03:04:02;1",
            "Character Event;2;Kamisato Ayaka;Character;5;2024-01-02 03:04:03;2",
        ]
    );
}

#[test]
fn reads_the_older_format() {
    let file = json!({
        "info": { "uid": "600000001", "uigf_version": "v2.3" },
        "list": [{ "gacha_type": "200", "name": "Le Catalyseur", "item_id": "", "id": "",
                   "rank_type": "3", "time": "2021-01-01 00:00:00" }],
    });
    let accounts = read(&file.to_string()).unwrap();
    assert_eq!((accounts[0].uid, accounts[0].timezone), (600_000_001, -5));
    let wish = &accounts[0].wishes[0];
    assert_eq!((wish.item, wish.name.as_str()), (0, "Le Catalyseur"));
    assert!(wish.id > 0 && !wish.is_real());
}

#[test]
fn reads_every_paimon_account() {
    let pull = |id: &str, pity: u32| json!({ "type": "weapon", "id": id, "time": "2021-01-01 00:00:00", "pity": pity });
    let mut second = pull("diluc", 1);
    second["code"] = json!("400");
    let file = json!({
        "wish-uid": "700000001",
        "wish-counter-standard": { "total": 3, "pulls": [
            pull("cool_steel", 1), pull("unknown_4_star", 9), pull("jean", 60),
        ]},
        "account2-wish-uid": 800_000_001,
        "account2-wish-counter-character-event": { "pulls": [second] },
        "locale": "en",
    });
    let accounts = read(&file.to_string()).unwrap();
    let first = accounts.iter().find(|a| a.uid == 700_000_001).unwrap();
    let stars: Vec<u8> = first.wishes.iter().map(|w| w.stars).collect();
    assert_eq!(stars, [3, 4, 5]);
    // Only where the list alone would give less.
    let pity: Vec<_> = first.wishes.iter().map(|w| w.pity).collect();
    assert_eq!(pity, [None, Some(9), Some(60)]);
    let other = accounts.iter().find(|a| a.uid == 800_000_001).unwrap();
    assert_eq!((other.wishes[0].gacha, other.timezone), (400, 8));
}

#[test]
fn refuses_what_it_cannot_fully_read() {
    for text in ["", "{}", "[]", r#"{"format":"GOOD"}"#] {
        assert!(read(text).is_err(), "{text}");
    }
    let unknown = json!([{ "gacha_type": "999", "time": "2024-01-02 03:04:05" }]);
    assert!(read(&file(unknown)).is_err());
}

#[test]
fn an_item_unknown_at_first_is_found_later() {
    let mut history = History::default();
    let entry = json!({ "gacha_type": "301", "name": "Someone New", "rank_type": "5",
                        "time": "2024-01-02 03:04:05", "id": "1704164640000000002" });
    let mut wish = record(&entry).unwrap();
    assert_eq!((wish.item, wish.name.as_str()), (0, "Someone New"));
    wish.name = "Diluc".into();
    history.merge(vec![wish]);
    assert_eq!(uigf(700_000_001, &history, 0).1, 1);
    identify(&mut history);
    assert_eq!(history.wishes[0].item, 10000016);
    assert_eq!(uigf(700_000_001, &history, 0).1, 0);
}
