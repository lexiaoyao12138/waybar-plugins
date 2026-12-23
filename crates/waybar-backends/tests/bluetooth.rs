use std::collections::HashMap;

use serde_json::{Value, json};
use waybar_backends::bluetooth::{BluetoothSnapshot, Group, Power, Scan};
use waybar_ipc::VALID_MODULES;
use zbus::fdo::ManagedObjects;
use zbus::zvariant::{OwnedValue, Str};

fn insert_interface<const N: usize>(
    objects: &mut ManagedObjects,
    path: &str,
    interface: &str,
    properties: [(&str, OwnedValue); N],
) {
    let props = properties
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect::<HashMap<_, _>>();
    objects
        .entry(path.try_into().unwrap())
        .or_default()
        .insert(interface.try_into().unwrap(), props);
}

fn bar(snapshot: &BluetoothSnapshot, active: bool) -> Value {
    let line = snapshot.to_bar_line(active);
    assert!(line.ends_with('\n'));
    serde_json::from_str(&line).unwrap()
}

#[test]
fn powered_off_adapter_keeps_waybar_actions_reachable() {
    let config: Value = serde_json::from_str(include_str!("../../../waybar/config.jsonc")).unwrap();
    let modules = config["modules-right"].as_array().unwrap();
    assert!(modules.contains(&json!("custom/bluetooth")));
    assert!(!modules.contains(&json!("bluetooth")));
    assert!(VALID_MODULES.contains(&"bluetooth"));
    let module = &config["custom/bluetooth"];
    for (field, suffix) in [
        ("exec", "watch bluetooth"),
        ("on-click", "cmd toggle bluetooth"),
        ("on-click-right", "cmd bluetooth-toggle-power"),
        ("on-click-middle", "cmd bluetooth-settings"),
    ] {
        assert!(module[field].as_str().unwrap().ends_with(suffix));
    }
    let mut objects = ManagedObjects::new();
    for (enabled, power, icon, class) in [
        (true, Power::On, "", "on"),
        (false, Power::Off, "󰂲", "off"),
        (true, Power::On, "", "on"),
    ] {
        insert_interface(
            &mut objects,
            "/org/bluez/hci0",
            "org.bluez.Adapter1",
            [("Powered", enabled.into())],
        );
        let snapshot = BluetoothSnapshot::from_bluez(&objects, Scan::Idle);
        assert_eq!(snapshot.power, power);
        assert_eq!(bar(&snapshot, false)["text"], icon);
        assert_eq!(bar(&snapshot, true)["text"], icon);
        assert_eq!(bar(&snapshot, true)["class"], json!([class, "active"]));
    }
}

#[test]
fn unavailable_service_and_absent_adapter_have_no_control() {
    let no_adapter = BluetoothSnapshot::from_bluez(&ManagedObjects::new(), Scan::Idle);
    assert_eq!(no_adapter.power, Power::NoAdapter);
    for snapshot in [BluetoothSnapshot::default(), no_adapter] {
        assert_eq!(bar(&snapshot, false)["text"], "");
        assert_eq!(bar(&snapshot, true)["class"], json!(["unavailable"]));
    }
}

#[test]
fn bluez_objects_keep_device_identity_groups_and_battery() {
    let mut objects = ManagedObjects::new();
    for adapter in ["hci0", "hci1"] {
        insert_interface(
            &mut objects,
            &format!("/org/bluez/{adapter}"),
            "org.bluez.Adapter1",
            [("Powered", true.into())],
        );
    }
    for (adapter, id, label, connected, paired) in [
        ("hci0", 1, "耳机", false, true),
        ("hci1", 1, "耳机", true, true),
        ("hci0", 2, "键盘", false, true),
        ("hci0", 3, "音箱", false, false),
        ("hci0", 4, "音箱", false, false),
        ("hci0", 5, "01-23-45-67-89-05", false, false),
        (
            "hci0",
            6,
            "00001800-0000-1000-8000-00805f9b34fb",
            false,
            false,
        ),
    ] {
        let addr = format!("01:23:45:67:89:{id:02}");
        let path = format!("/org/bluez/{adapter}/dev_{}", addr.replace(':', "_"));
        insert_interface(
            &mut objects,
            &path,
            "org.bluez.Device1",
            [
                ("Address", Str::from(addr).into()),
                ("Alias", Str::from(label).into()),
                ("Connected", connected.into()),
                ("Paired", paired.into()),
            ],
        );
        if connected {
            insert_interface(
                &mut objects,
                &path,
                "org.bluez.Battery1",
                [("Percentage", 0u8.into())],
            );
        }
    }
    let snapshot = BluetoothSnapshot::from_bluez(&objects, Scan::Active);
    let groups: Vec<_> = snapshot.devices.iter().map(|device| device.group).collect();
    assert_eq!(
        groups,
        [Group::Connected, Group::Known, Group::Nearby, Group::Nearby]
    );
    assert_eq!(snapshot.devices[0].battery, Some(0));
    assert_eq!(snapshot.connected_count(), 1);
    assert_ne!(snapshot.devices[2].address, snapshot.devices[3].address);
    assert_eq!(bar(&snapshot, false)["text"], "󰂱");
    assert_eq!(bar(&snapshot, false)["class"], json!(["connected"]));
    assert_eq!(
        BluetoothSnapshot::from_bluez(&objects, Scan::Idle)
            .devices
            .len(),
        2
    );

    insert_interface(
        &mut objects,
        "/org/bluez/hci1",
        "org.bluez.Adapter1",
        [("Powered", false.into())],
    );
    let single = BluetoothSnapshot::from_bluez(&objects, Scan::Idle);
    assert_eq!(single.power, Power::On);
    assert_eq!(single.connected_count(), 0);
    assert_eq!(bar(&single, false)["text"], "");
    insert_interface(
        &mut objects,
        "/org/bluez/hci0",
        "org.bluez.Adapter1",
        [("Powered", false.into())],
    );
    let off = BluetoothSnapshot::from_bluez(&objects, Scan::Active);
    assert!(off.devices.is_empty());
    assert_eq!(off.scan, Scan::Idle);
    assert_eq!(bar(&off, false)["text"], "󰂲");
}
