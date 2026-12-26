use std::collections::{HashMap, HashSet};

use waybar_ipc::make_bar_line;

use crate::audio::{AudioStream, toggle_stream_mute};

mod mpris;
pub use mpris::{MediaMonitor, Player};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Media,
    Audio,
    Video,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Previous,
    PlayPause,
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Player(String),
    Stream(u32),
}

#[derive(Clone, Debug)]
pub enum MediaAction {
    Playback(String, Transport),
    Mute(u32),
}

impl MediaAction {
    pub fn target(&self) -> Target {
        match self {
            Self::Playback(owner, _) => Target::Player(owner.clone()),
            Self::Mute(id) => Target::Stream(*id),
        }
    }

    pub fn run(&self) -> bool {
        match self {
            Self::Playback(owner, op) => mpris::control(owner, *op).is_ok(),
            Self::Mute(id) => toggle_stream_mute(*id),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    Player(&'a Player),
    Stream(&'a AudioStream),
}

impl Source<'_> {
    pub fn target(self) -> Target {
        match self {
            Self::Player(player) => Target::Player(player.owner.clone()),
            Self::Stream(stream) => Target::Stream(stream.id),
        }
    }

    pub fn playing(self) -> bool {
        match self {
            Self::Player(player) => player.playing,
            Self::Stream(stream) => !stream.corked,
        }
    }

    pub fn kind(self) -> MediaKind {
        match self {
            Self::Player(player) => player.kind,
            Self::Stream(stream) if stream.role == "video" => MediaKind::Video,
            Self::Stream(_) => MediaKind::Audio,
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Player(player) if !player.title.is_empty() => player.title.clone(),
            Self::Player(player) => player.app.clone(),
            Self::Stream(stream) => {
                stream_title(stream).unwrap_or_else(|| clean_text(&stream.name))
            }
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Player(player) => {
                let app = &player.app;
                if player.artist.is_empty() || player.artist == player.app {
                    return app.to_owned();
                }
                format!("{app} · {}", player.artist)
            }
            Self::Stream(stream) if stream_title(stream).is_some() => clean_text(&stream.name),
            Self::Stream(stream) => format!("音频流 {}", stream.id),
        }
    }

    pub fn action(self, command: Transport) -> Option<MediaAction> {
        match self {
            Self::Player(player) if player.supports(command) => {
                Some(MediaAction::Playback(player.owner.clone(), command))
            }
            Self::Stream(stream) if command == Transport::PlayPause => {
                Some(MediaAction::Mute(stream.id))
            }
            _ => None,
        }
    }
}

fn clean_text(input: &str) -> String {
    input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

fn stream_title(stream: &AudioStream) -> Option<String> {
    let media = clean_text(&stream.media_name);
    let title = media
        .strip_suffix(&format!(" - {}", stream.name))
        .unwrap_or(&media)
        .trim();
    if title.is_empty()
        || title.eq_ignore_ascii_case(&stream.name)
        || ["audio", "audiostream", "audio stream", "playback", "stream"]
            .iter()
            .any(|generic| title.eq_ignore_ascii_case(generic))
    {
        return None;
    }
    Some(title.to_owned())
}

pub fn stream_titles(players: &[Player], streams: &[AudioStream]) -> Vec<String> {
    streams
        .iter()
        .map(|stream| {
            if let Some(title) = stream_title(stream) {
                return title;
            }
            let mut candidates = players
                .iter()
                .filter(|p| !p.title.is_empty() && match_score(p, stream, false) > 0);
            if let Some(player) = candidates.next()
                && candidates.next().is_none()
                && streams
                    .iter()
                    .filter(|s| match_score(player, s, false) > 0)
                    .count()
                    == 1
            {
                return player.title.clone();
            }
            if is_browser_stream(stream)
                || streams
                    .iter()
                    .any(|s| s.id != stream.id && s.name == stream.name)
            {
                return format!("音频流 {}", stream.id);
            }
            String::new()
        })
        .collect()
}

fn is_browser_stream(stream: &AudioStream) -> bool {
    matches!(
        stream.binary.as_str(),
        "firefox" | "firefox-bin" | "chrome" | "chromium" | "brave" | "vivaldi" | "msedge"
    )
}

fn match_score(player: &Player, stream: &AudioStream, linked: bool) -> u8 {
    let title = !player.title.is_empty() && stream.media_name.contains(&player.title);
    let continuity = match (player.playing, stream.corked) {
        (false, true) if is_browser_stream(stream) => 3,
        _ if linked => 2,
        (playing, corked) => u8::from(playing != corked),
    };
    if player.pid.is_some() && player.pid == stream.pid {
        if !title && continuity == 0 && is_browser_stream(stream) {
            return 0;
        }
        return 8 + u8::from(title) * 4 + continuity;
    }
    let app = player.app.eq_ignore_ascii_case(&stream.name)
        || (!player.desktop.is_empty()
            && (player.desktop.eq_ignore_ascii_case(&stream.binary)
                || player.desktop.eq_ignore_ascii_case(&stream.name)));
    if !app {
        return 0;
    }
    if title {
        return 4 + continuity;
    }
    if stream.pid.is_none() || player.pid.is_none() || (continuity > 0 && is_browser_stream(stream))
    {
        return 1 + continuity;
    }
    0
}

struct LinkedStream {
    title: String,
    id: u32,
    pid: Option<u32>,
    media_name: String,
}

impl LinkedStream {
    fn matches(&self, stream: &AudioStream) -> bool {
        if self.pid != stream.pid {
            return false;
        }
        self.id == stream.id
            || (is_browser_stream(stream)
                && self.pid.is_some()
                && !self.media_name.is_empty()
                && self.media_name == stream.media_name)
    }
}

#[derive(Default)]
pub struct MediaLinks {
    by_player: HashMap<String, LinkedStream>,
    independent: HashSet<u32>,
}

fn is_media(stream: &AudioStream) -> bool {
    !matches!(stream.role.as_str(), "event" | "notification")
}

impl MediaLinks {
    pub fn update(&mut self, players: &[Player], streams: &[AudioStream]) {
        // Firefox may replace a paused stream before MPRIS reports the resume.
        self.by_player
            .retain(|owner, _| players.iter().any(|p| p.owner == *owner));
        let mut candidates = Vec::new();
        for (i, player) in players.iter().enumerate() {
            let last = self
                .by_player
                .get(&player.owner)
                .filter(|s| s.title == player.title);
            for (j, stream) in streams.iter().enumerate().filter(|(_, s)| is_media(s)) {
                let linked = last.is_some_and(|s| s.matches(stream));
                if player.playing
                    && last.is_some()
                    && !linked
                    && self.independent.contains(&stream.id)
                    && is_browser_stream(stream)
                {
                    continue;
                }
                let score = match_score(player, stream, linked);
                if score > 0 {
                    let same_id = last.is_some_and(|s| s.id == stream.id);
                    candidates.push((std::cmp::Reverse((score, same_id, stream.id)), i, j));
                }
            }
        }
        candidates.sort_unstable();
        self.independent.clear();
        self.independent
            .extend(streams.iter().filter(|s| is_media(s)).map(|s| s.id));
        let mut assigned = vec![false; players.len()];
        for (_, i, j) in candidates {
            let stream = &streams[j];
            if assigned[i] || !self.independent.remove(&stream.id) {
                continue;
            }
            assigned[i] = true;
            self.by_player.insert(
                players[i].owner.clone(),
                LinkedStream {
                    title: players[i].title.clone(),
                    id: stream.id,
                    pid: stream.pid,
                    media_name: stream.media_name.clone(),
                },
            );
        }
    }

    pub fn sources<'a>(
        &self,
        players: &'a [Player],
        streams: &'a [AudioStream],
    ) -> Vec<Source<'a>> {
        players
            .iter()
            .map(Source::Player)
            .chain(
                streams
                    .iter()
                    .filter(|s| self.independent.contains(&s.id))
                    .map(Source::Stream),
            )
            .collect()
    }
}

pub fn media_bar_action(players: &[Player], command: Transport) -> Option<MediaAction> {
    let player = players.iter().min_by_key(|p| (!p.playing, p.bar_order))?;
    Source::Player(player).action(command)
}

pub fn media_bar_line(sources: &[Source<'_>], active: bool) -> String {
    let playing = sources.iter().any(|source| source.playing());
    let mut classes = Vec::new();
    if active {
        classes.push("active");
    }
    if !playing {
        classes.push("paused");
    }
    let text = if sources.is_empty() { "" } else { "󰝚" };
    make_bar_line(text, "", &classes, None)
}
