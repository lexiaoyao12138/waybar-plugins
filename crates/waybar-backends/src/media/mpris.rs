use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;

use super::{MediaKind, Transport, clean_text};

const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PLAYERCTLD: &str = "org.mpris.MediaPlayer2.playerctld";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
type Properties = HashMap<String, OwnedValue>;

#[derive(Debug, Clone)]
pub struct Player {
    pub owner: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub kind: MediaKind,
    pub playing: bool,
    pub length: Option<Duration>,
    pub(super) bar_order: usize,
    pub(super) desktop: String,
    pub(super) pid: Option<u32>,
    can_toggle: bool,
    can_previous: bool,
    can_next: bool,
    position: Option<Duration>,
    rate: f64,
    sampled: Instant,
}

impl Player {
    pub fn supports(&self, command: Transport) -> bool {
        match command {
            Transport::Previous => self.can_previous,
            Transport::PlayPause => self.can_toggle,
            Transport::Next => self.can_next,
        }
    }

    pub fn has_progress(&self) -> bool {
        self.position.is_some() && self.length.is_some()
    }

    pub fn position_at(&self, now: Instant) -> Option<Duration> {
        let position = self.position?;
        let delta = if self.playing {
            now.saturating_duration_since(self.sampled)
                .mul_f64(self.rate)
        } else {
            Duration::ZERO
        };
        Some(
            position
                .saturating_add(delta)
                .min(self.length.unwrap_or(Duration::MAX)),
        )
    }
}

fn text(props: &Properties, key: &str) -> String {
    props
        .get(key)
        .and_then(|value| <&str>::try_from(value).ok())
        .map(clean_text)
        .unwrap_or_default()
}

fn duration(props: &Properties, key: &str) -> Option<Duration> {
    let micros = i64::try_from(props.get(key)?).ok()?;
    u64::try_from(micros).ok().map(Duration::from_micros)
}

fn kind(metadata: &Properties) -> MediaKind {
    let url = text(metadata, "xesam:url").to_ascii_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let extension = path.rsplit('.').next().unwrap_or_default();
    if matches!(
        extension,
        "mp4" | "webm" | "m4v" | "mkv" | "avi" | "mov" | "mpg" | "mpeg" | "flv" | "wmv" | "ogv"
    ) || path.contains("youtube.com/")
        || path.contains("bilibili.com/")
        || path.contains("youtu.be/")
    {
        return MediaKind::Video;
    }
    if matches!(
        extension,
        "m4a" | "mp3" | "aac" | "ogg" | "oga" | "opus" | "flac" | "wav" | "aiff" | "wma"
    ) {
        return MediaKind::Audio;
    }
    MediaKind::Media
}

fn properties(connection: &Connection, owner: &str, interface: &str) -> zbus::Result<Properties> {
    let msg = connection.call_method(
        Some(owner),
        PATH,
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &(interface,),
    )?;
    msg.body().deserialize()
}

fn read_player(
    connection: &Connection,
    dbus: &DBusProxy<'_>,
    owner: &str,
    name: &str,
    bar_order: usize,
) -> zbus::Result<Option<Player>> {
    let mut props = properties(connection, owner, PLAYER)?;
    let playing = match text(&props, "PlaybackStatus").as_str() {
        "Playing" => true,
        "Paused" => false,
        _ => return Ok(None),
    };
    let sampled = Instant::now();
    let root = properties(connection, owner, ROOT).unwrap_or_default();
    let identity = text(&root, "Identity");
    let app = if identity.is_empty() {
        name.split('.').next().unwrap_or(name).to_owned()
    } else {
        identity
    };
    let app = if app.eq_ignore_ascii_case("firefox") || app.eq_ignore_ascii_case("mozilla firefox")
    {
        "Firefox".to_owned()
    } else {
        app
    };
    let mut metadata = props
        .remove("Metadata")
        .and_then(|v| Properties::try_from(v).ok())
        .unwrap_or_default();
    let title = text(&metadata, "xesam:title");
    let artist = metadata
        .remove("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .map(|names| clean_text(&names.join("、")))
        .unwrap_or_default();
    let flag = |key: &str| {
        props
            .get(key)
            .and_then(|value| bool::try_from(value).ok())
            .unwrap_or(false)
    };
    let control = flag("CanControl");
    Ok(Some(Player {
        owner: owner.to_owned(),
        bar_order,
        pid: dbus.get_connection_unix_process_id(owner.try_into()?).ok(),
        app,
        desktop: text(&root, "DesktopEntry"),
        title,
        artist,
        playing,
        kind: kind(&metadata),
        length: duration(&metadata, "mpris:length").filter(|d| !d.is_zero()),
        position: duration(&props, "Position"),
        rate: props
            .get("Rate")
            .and_then(|v| f64::try_from(v).ok())
            .filter(|r| r.is_finite() && (0.0..=100.0).contains(r))
            .unwrap_or(1.0),
        sampled,
        can_toggle: control && flag(if playing { "CanPause" } else { "CanPlay" }),
        can_previous: control && flag("CanGoPrevious"),
        can_next: control && flag("CanGoNext"),
    }))
}

fn session() -> zbus::Result<Connection> {
    Builder::session()?
        .method_timeout(Duration::from_millis(1200))
        .build()
}

fn players(connection: &Connection) -> zbus::Result<Vec<Player>> {
    let dbus = DBusProxy::new(connection)?;
    let mut players = Vec::new();
    let mut seen = HashSet::new();
    let services: Vec<_> = dbus
        .list_names()?
        .into_iter()
        .filter(|service| service.as_str().starts_with(BUS_PREFIX))
        .collect();
    let order = if services.len() > 2 && services.iter().any(|s| s.as_str() == PLAYERCTLD) {
        properties(connection, PLAYERCTLD, "com.github.altdesktop.playerctld")
            .ok()
            .and_then(|mut props| props.remove("PlayerNames"))
            .and_then(|value| Vec::<String>::try_from(value).ok())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for (index, service) in services.iter().enumerate() {
        if service.as_str() == PLAYERCTLD {
            continue;
        }
        let name = &service.as_str()[BUS_PREFIX.len()..];
        let Ok(owner) = dbus.get_name_owner(service.as_str().try_into()?) else {
            continue;
        };
        if !seen.insert(owner.clone()) {
            continue;
        }
        let bar_order = order
            .iter()
            .position(|entry| entry == service.as_str())
            .unwrap_or(order.len() + index);
        if let Ok(Some(player)) = read_player(connection, &dbus, owner.as_str(), name, bar_order) {
            players.push(player);
        }
    }
    players.sort_by(|a, b| {
        a.owner
            .len()
            .cmp(&b.owner.len())
            .then(a.owner.cmp(&b.owner))
    });
    Ok(players)
}

pub(super) fn control(owner: &str, command: Transport) -> zbus::Result<()> {
    let method = match command {
        Transport::Previous => "Previous",
        Transport::PlayPause => "PlayPause",
        Transport::Next => "Next",
    };
    let destination = zbus::names::UniqueName::try_from(owner)?;
    session()?.call_method(Some(destination), PATH, Some(PLAYER), method, &())?;
    Ok(())
}

pub struct MediaMonitor {
    wake: SyncSender<()>,
}

impl MediaMonitor {
    pub fn start(mut publish: impl FnMut(Vec<Player>) -> bool + Send + 'static) -> Self {
        let (wake, changes) = mpsc::sync_channel(1);
        let signals = wake.clone();
        thread::spawn(move || {
            loop {
                let _ = watch_players(&signals);
                if signals.send(()).is_err() {
                    return;
                }
                thread::sleep(Duration::from_secs(4));
            }
        });
        thread::spawn(move || {
            let mut connection = None;
            loop {
                match changes.recv_timeout(Duration::from_secs(30)) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Ok(()) => {
                        thread::sleep(Duration::from_millis(75));
                        while changes.try_recv().is_ok() {}
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if connection.is_none() {
                    connection = session().ok();
                }
                let Some(bus) = &connection else { continue };
                match players(bus) {
                    Ok(snapshot) => {
                        if !publish(snapshot) {
                            return;
                        }
                    }
                    Err(_) => connection = None,
                }
            }
        });
        Self { wake }
    }

    pub fn refresh(&self) {
        let _ = self.wake.try_send(());
    }
}

fn watch_players(wake: &SyncSender<()>) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let messages = MessageIterator::from(&connection);
    let dbus = DBusProxy::new(&connection)?;
    dbus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg0ns(ROOT)?
            .build(),
    )?;
    dbus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .path(PATH)?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .arg0ns(ROOT)?
            .build(),
    )?;
    dbus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .path(PATH)?
            .interface(PLAYER)?
            .member("Seeked")?
            .build(),
    )?;
    let _ = wake.try_send(());
    for message in messages {
        let message = message?;
        let header = message.header();
        if matches!(
            header.member().map(|member| member.as_str()),
            Some("NameOwnerChanged" | "PropertiesChanged" | "Seeked")
        ) && let Err(mpsc::TrySendError::Disconnected(_)) = wake.try_send(())
        {
            break;
        }
    }
    Ok(())
}
