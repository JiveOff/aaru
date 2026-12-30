//! IDs seen in a real session (7.3), at the places the game announced.

#![expect(clippy::unwrap_used, reason = "only a test")]

use aaru_core::lang::Lang;
use aaru_core::map::zones::Zones;

fn table() -> Zones {
    Zones::project(Lang::English).unwrap()
}

#[test]
fn captured_zones_are_in_the_right_region() {
    let table = table();
    for (id, region) in [
        (3, "Mondstadt"),
        (5, "Liyue"),
        (7, "Liyue"),
        (33, "Fontaine"),
        (35, "Fontaine"),
        (56, "Snezhnaya"),
    ] {
        assert_eq!(table.zone(id).unwrap().region, region, "zone {id}");
    }
}

#[test]
fn captured_subzones_and_teapot_are_named() {
    let table = table();
    assert_eq!(table.subzone(501), Some("Stone Gate"));
    assert_eq!(table.subzone(701), Some("Liyue Harbor"));
    assert_eq!(table.subzone(5604), Some("Snezhnograd"));
    assert!(table.subzone(3501).is_some() && table.subzone(3519).is_some());
    assert_eq!(table.scene(2002), Some("Serenitea Pot"));
}

#[test]
fn zones_and_subzones_do_not_mix() {
    // 501 exists at both levels, with different names.
    let table = table();
    assert_eq!(table.zone(501).unwrap().region, "Veluriyam Mirage");
    assert_eq!(table.zone(999_999), None);
    assert_eq!(table.scene(3), None);
}

#[test]
fn every_main_region_has_an_image_in_every_language() {
    for lang in Lang::ALL {
        let table = Zones::project(lang).unwrap();
        for id in [3, 5, 11, 24, 35, 45, 70, 56] {
            let region = &table.zone(id).unwrap().region;
            assert!(table.image(region).is_some(), "{region}");
        }
    }
}

#[test]
fn french_names_are_available() {
    let table = Zones::project(Lang::French).unwrap();
    assert_eq!(table.subzone(701), Some("Port de Liyue"));
    assert_eq!(table.scene(2002), Some("Sérénithéière"));
    assert_eq!(table.dungeon(), "Donjon");
}
