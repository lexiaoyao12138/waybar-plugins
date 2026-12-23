use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::Duration;

use waybar_ipc::make_bar_line;
use zbus::blocking::{Connection, MessageIterator, Proxy, connection::Builder, fdo::DBusProxy};
use zbus::fdo::ManagedObjects;
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{MatchRule, Message};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power {
    #[default]
    Unavailable,
    NoAdapter,
    Off,
    On,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Connected,
    Known,
    Nearby,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub path: OwnedObjectPath,
    pub name: String,
    pub address: String,
    pub group: Group,
    pub battery: Option<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scan {
    #[default]
    Idle,
    Active,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BluetoothSnapshot {
    pub power: Power,
    pub devices: Vec<Device>,
    pub scan: Scan,
}

impl BluetoothSnapshot {
    pub fn from_bluez(objects: &ManagedObjects, scan: Scan) -> Self {
        let powered = adapters(objects, true);
        if powered.is_empty() {
            let power = if adapters(objects, false).is_empty() {
                Power::NoAdapter
            } else {
                Power::Off
            };
            return Self {
                power,
                devices: Vec::new(),
                scan: Scan::Idle,
            };
        }
        Self {
            power: Power::On,
            devices: devices(objects, &powered, scan == Scan::Active),
            scan,
        }
    }

    pub fn connected_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|d| d.group == Group::Connected)
            .count()
    }

    pub fn to_bar_line(&self, active: bool) -> String {
        let (icon, class, tip) = match (self.power, self.connected_count()) {
            (Power::Unavailable | Power::NoAdapter, _) => {
                return make_bar_line("", "", &["unavailable"], None);
            }
            (Power::Off, _) => ("󰂲", "off", "蓝牙已关闭".to_owned()),
            (Power::On, 0) => ("", "on", "蓝牙已开启".to_owned()),
            (Power::On, count) => ("󰂱", "connected", format!("已连接 {count} 台蓝牙设备")),
        };
        make_bar_line(
            icon,
            &tip,
            &[class, if active { "active" } else { "" }],
            None,
        )
    }
}

type Properties = HashMap<String, OwnedValue>;

fn flag(properties: &Properties, key: &str) -> bool {
    properties.get(key).and_then(|v| bool::try_from(v).ok()) == Some(true)
}

fn text<'a>(properties: &'a Properties, key: &str) -> Option<&'a str> {
    <&str>::try_from(properties.get(key)?)
        .ok()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

// 移植自 omacom/omarchy@31386c5 的 shell/plugins/panels/bluetooth/Model.js。
fn human_name(name: &str) -> bool {
    let hex = |s: &str| s.bytes().all(|c| c.is_ascii_hexdigit());
    if let Some(id) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        return !(4..=32).contains(&id.len()) || !hex(id);
    }
    let parts = name.split([':', '-']);
    let lengths: Vec<_> = parts.clone().map(str::len).collect();
    !matches!(
        lengths.as_slice(),
        [2, 2, 2, 2, 2, 2] | [8, 4, 4, 4, 12] | [32]
    ) || !parts.clone().all(hex)
}

fn devices(objects: &ManagedObjects, powered: &[&OwnedObjectPath], nearby: bool) -> Vec<Device> {
    let mut devices = Vec::new();
    for (path, interfaces) in objects {
        let Some(props) = interfaces.get(DEVICE) else {
            continue;
        };
        let Some((adapter, _)) = path.rsplit_once('/') else {
            continue;
        };
        if !powered.iter().any(|p| p.as_str() == adapter) {
            continue;
        }
        let group = if flag(props, "Connected") {
            Group::Connected
        } else if ["Paired", "Bonded", "Trusted"]
            .iter()
            .any(|key| flag(props, key))
        {
            Group::Known
        } else if nearby {
            Group::Nearby
        } else {
            continue;
        };
        let Some(address) = text(props, "Address") else {
            continue;
        };
        let name = ["Alias", "Name"]
            .into_iter()
            .filter_map(|key| text(props, key))
            .find(|s| human_name(s));
        if group == Group::Nearby && name.is_none() {
            continue;
        }
        let name = name.unwrap_or(address).replace(char::is_control, " ");
        let battery = interfaces
            .get(BATTERY)
            .and_then(|b| b.get("Percentage"))
            .and_then(|v| u8::try_from(v).ok())
            .filter(|v| *v <= 100);
        devices.push(Device {
            path: path.clone(),
            name,
            address: address.to_ascii_uppercase(),
            group,
            battery,
        });
    }
    devices.sort_by(|a, b| {
        (&a.address, a.group, a.path.as_str()).cmp(&(&b.address, b.group, b.path.as_str()))
    });
    devices.dedup_by(|a, b| a.address == b.address);
    devices.sort_by_cached_key(|d| (d.group, d.name.to_lowercase()));
    devices
}

fn managed_objects(bus: &Connection) -> zbus::Result<Option<ManagedObjects>> {
    // 通过唯一名称读取，避免状态查询自动启动已停止的蓝牙服务。
    let owner = match DBusProxy::new(bus)?.get_name_owner(BLUEZ.try_into()?) {
        Ok(owner) => owner,
        Err(zbus::fdo::Error::NameHasNoOwner(_)) => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    Proxy::new(
        bus,
        owner.as_str(),
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )?
    .call("GetManagedObjects", &())
    .map(Some)
}

fn adapters(objects: &ManagedObjects, powered: bool) -> Vec<&OwnedObjectPath> {
    let mut paths: Vec<_> = objects
        .iter()
        .filter(|(_, interfaces)| {
            interfaces
                .get(ADAPTER)
                .is_some_and(|p| flag(p, "Powered") == powered)
        })
        .map(|(path, _)| path)
        .collect();
    paths.sort_by_key(|p| p.as_str());
    paths
}

fn unblock_adapter(path: &OwnedObjectPath) {
    let Some((_, hci)) = path.rsplit_once('/') else {
        return;
    };
    let Ok(entries) = fs::read_dir(format!("/sys/class/bluetooth/{hci}")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix("rfkill")) else {
            continue;
        };
        if id.parse::<u32>().is_ok()
            && fs::read_to_string(entry.path().join("soft")).is_ok_and(|v| v.trim() == "1")
        {
            let _ = Command::new("rfkill").args(["unblock", id]).output();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BluetoothAction {
    Power(bool),
    Pair(OwnedObjectPath),
    Connect(OwnedObjectPath),
    Disconnect(OwnedObjectPath),
    Forget(OwnedObjectPath),
}

impl BluetoothAction {
    pub fn device_path(&self) -> Option<&str> {
        match self {
            Self::Power(_) => None,
            Self::Pair(p) | Self::Connect(p) | Self::Disconnect(p) | Self::Forget(p) => {
                Some(p.as_str())
            }
        }
    }

    pub fn run(&self) -> zbus::Result<()> {
        let bus = Builder::system()?
            .method_timeout(Duration::from_secs(25))
            .build()?;
        match self {
            Self::Power(enabled) => {
                let objects =
                    managed_objects(&bus)?.ok_or(zbus::Error::Failure("蓝牙服务不可用".into()))?;
                for path in adapters(&objects, !enabled) {
                    if *enabled {
                        unblock_adapter(path);
                    }
                    Proxy::new(&bus, BLUEZ, path.as_str(), ADAPTER)?
                        .set_property("Powered", *enabled)?;
                }
            }
            Self::Forget(path) => {
                let (adapter, _) = path.rsplit_once('/').ok_or(zbus::Error::MissingField)?;
                Proxy::new(&bus, BLUEZ, adapter, ADAPTER)?
                    .call::<_, _, ()>("RemoveDevice", &(path,))?;
            }
            Self::Disconnect(path) => {
                Proxy::new(&bus, BLUEZ, path.as_str(), DEVICE)?
                    .call::<_, _, ()>("Disconnect", &())?;
            }
            Self::Pair(path) | Self::Connect(path) => {
                let device = Proxy::new(&bus, BLUEZ, path.as_str(), DEVICE)?;
                if matches!(self, Self::Pair(_)) {
                    device.call::<_, _, ()>("Pair", &())?;
                    device.set_property("Trusted", true)?;
                }
                match device.call::<_, _, ()>("Connect", &()) {
                    Err(zbus::Error::MethodError(name, _, _))
                        if name == "org.bluez.Error.AlreadyConnected" => {}
                    result => result?,
                }
            }
        }
        Ok(())
    }
}

pub struct BluetoothMonitor {
    scan: Arc<AtomicBool>,
    wake: SyncSender<()>,
}

impl BluetoothMonitor {
    pub fn start(mut publish: impl FnMut(BluetoothSnapshot) -> bool + Send + 'static) -> Self {
        let (wake, events) = mpsc::sync_channel(1);
        let scan = Arc::new(AtomicBool::new(false));
        let watching = scan.clone();
        let signals = wake.clone();
        thread::spawn(move || {
            loop {
                let _ = watch_signals(&signals);
                if signals.send(()).is_err() {
                    return;
                }
                thread::sleep(Duration::from_secs(5));
            }
        });
        thread::spawn(move || {
            let mut previous = None;
            loop {
                let result = watch_snapshots(&events, &watching, |snapshot| {
                    if previous.as_ref() == Some(&snapshot) {
                        return true;
                    }
                    previous = Some(snapshot.clone());
                    publish(snapshot)
                });
                if result.is_ok() || !publish(BluetoothSnapshot::default()) {
                    return;
                }
                previous = None;
                thread::sleep(Duration::from_secs(5));
            }
        });
        Self { scan, wake }
    }

    pub fn set_scanning(&self, enabled: bool) {
        self.scan.store(enabled, Ordering::Relaxed);
        self.refresh();
    }

    pub fn refresh(&self) {
        let _ = self.wake.try_send(());
    }
}

fn watch_signals(wake: &SyncSender<()>) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let signals = MessageIterator::from(&bus);
    let dbus = DBusProxy::new(&bus)?;
    dbus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BLUEZ)?
            .build(),
    )?;
    dbus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .add_arg(BLUEZ)?
            .build(),
    )?;
    let _ = wake.try_send(());
    for message in signals {
        if relevant(&message?)
            && let Err(mpsc::TrySendError::Disconnected(_)) = wake.try_send(())
        {
            break;
        }
    }
    Ok(())
}

fn relevant(message: &Message) -> bool {
    let header = message.header();
    match header.member().map(|m| m.as_str()) {
        Some("PropertiesChanged") => {
            let body = message.body();
            let Ok((interface, changed, invalid)) =
                body.deserialize::<(&str, Properties, Vec<&str>)>()
            else {
                return false;
            };
            matches!(interface, ADAPTER | DEVICE | BATTERY)
                && changed
                    .keys()
                    .map(String::as_str)
                    .chain(invalid)
                    .any(|key| {
                        matches!(
                            key,
                            "Powered"
                                | "Discovering"
                                | "Connected"
                                | "Paired"
                                | "Bonded"
                                | "Trusted"
                                | "Alias"
                                | "Name"
                                | "Percentage"
                        )
                    })
        }
        Some("InterfacesAdded" | "InterfacesRemoved" | "NameOwnerChanged") => true,
        _ => false,
    }
}

fn watch_snapshots(
    events: &Receiver<()>,
    scan: &AtomicBool,
    mut publish: impl FnMut(BluetoothSnapshot) -> bool,
) -> zbus::Result<()> {
    let bus = Builder::system()?
        .method_timeout(Duration::from_secs(4))
        .build()?;
    let mut session: Option<OwnedObjectPath> = None;
    loop {
        let snapshot = if let Some(objects) = managed_objects(&bus)? {
            let state =
                update_discovery(&bus, &objects, scan.load(Ordering::Relaxed), &mut session)?;
            BluetoothSnapshot::from_bluez(&objects, state)
        } else {
            session = None;
            BluetoothSnapshot::default()
        };
        if !publish(snapshot) || events.recv().is_err() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(60));
        let _ = events.try_recv();
    }
}

fn update_discovery(
    bus: &Connection,
    objects: &ManagedObjects,
    scan: bool,
    session: &mut Option<OwnedObjectPath>,
) -> zbus::Result<Scan> {
    let target = adapters(objects, true).into_iter().next().filter(|_| scan);
    if session.as_ref() != target
        && let Some(path) = session.take()
        && objects
            .get(&path)
            .and_then(|o| o.get(ADAPTER))
            .is_some_and(|p| flag(p, "Powered"))
    {
        Proxy::new(bus, BLUEZ, path.as_str(), ADAPTER)?.call::<_, _, ()>("StopDiscovery", &())?;
    }
    let Some(path) = target else {
        return Ok(Scan::Idle);
    };
    if session.is_some() && flag(&objects[path][ADAPTER], "Discovering") {
        return Ok(Scan::Active);
    }
    let adapter = Proxy::new(bus, BLUEZ, path.as_str(), ADAPTER)?;
    match adapter.call::<_, _, ()>("StartDiscovery", &()) {
        Ok(()) => {
            *session = Some(path.clone());
            Ok(Scan::Active)
        }
        Err(zbus::Error::MethodError(name, _, _))
            if session.is_some() && name == "org.bluez.Error.InProgress" =>
        {
            Ok(Scan::Active)
        }
        Err(_) => Ok(Scan::Failed),
    }
}
