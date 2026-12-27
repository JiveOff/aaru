//! ID relevés sur une vraie session (7.3), aux endroits annoncés en jeu.

use std::path::Path;

use rust_rp::zones::Zones;

fn table() -> Zones {
    Zones::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("data/zones.toml")).unwrap()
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
    assert_eq!(table.subzone(501), Some("Porte de Pierre"));
    assert_eq!(table.subzone(701), Some("Port de Liyue"));
    assert_eq!(table.subzone(5604), Some("Snezhnograd"));
    assert!(table.subzone(3501).is_some() && table.subzone(3519).is_some());
    assert_eq!(table.scene(2002), Some("Sérénithéière"));
}

#[test]
fn zones_and_subzones_do_not_mix() {
    // 501 existe aux deux niveaux, avec des noms différents.
    let table = table();
    assert_eq!(table.zone(501).unwrap().region, "Mirage de veluriyam");
    assert_eq!(table.zone(999_999), None);
    assert_eq!(table.scene(3), None);
}
