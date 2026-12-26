use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use serde_json::Value;
use waybar_backends::audio::{AudioStream, query_audio_snapshot};
use waybar_backends::media::{
    MediaLinks, MediaMonitor, Player, Source, Target, Transport, media_bar_action, media_bar_line,
    stream_titles,
};
use waybar_ipc::VALID_MODULES;

fn sources<'a>(players: &'a [Player], streams: &'a [AudioStream]) -> Vec<Source<'a>> {
    let mut links = MediaLinks::default();
    links.update(players, streams);
    links.sources(players, streams)
}

fn bar(items: &[Source<'_>], active: bool) -> Value {
    serde_json::from_str(&media_bar_line(items, active)).unwrap()
}

#[test]
fn music_icon_and_scrolling_title_share_one_panel_without_tooltips() {
    let config: Value = serde_json::from_str(include_str!("../../../waybar/config.jsonc")).unwrap();
    let modules = config["modules-center"].as_array().unwrap();
    assert!(
        modules
            .windows(2)
            .any(|pair| pair[0] == "custom/media" && pair[1] == "mpris")
    );
    assert!(VALID_MODULES.contains(&"media"));
    let icon = &config["custom/media"];
    assert!(icon["exec"].as_str().unwrap().ends_with("watch media"));
    assert!(
        icon["on-click"]
            .as_str()
            .unwrap()
            .ends_with("cmd toggle media")
    );
    assert_eq!(config["mpris"]["on-click"], icon["on-click"]);
    assert_eq!(config["mpris"]["format"], "");
    assert_eq!(config["mpris"]["title-width"], 160);
    for name in ["custom/media", "mpris"] {
        assert_eq!(config[name]["tooltip"], false);
        assert!(config[name].get("tooltip-format").is_none());
    }
    for (button, action) in [
        ("on-click-middle", "media-previous"),
        ("on-click-right", "media-next"),
    ] {
        assert!(icon[button].as_str().unwrap().ends_with(action));
    }
    assert_eq!(icon["hide-empty-text"], true);
    assert_eq!(bar(&sources(&[], &[]), false)["text"], "");
}

struct MediaProcess(Child);

impl MediaProcess {
    fn paused_mpv(title: &str) -> Self {
        let script = std::env::var("MPRIS_PLUGIN")
            .unwrap_or_else(|_| "/usr/lib/mpv-mpris/mpris.so".to_owned());
        let child = Command::new("mpv")
            .args([
                "--no-config",
                "--no-terminal",
                "--vo=null",
                "--ao=null",
                "--pause",
            ])
            .arg(format!("--script={script}"))
            .arg(format!("--force-media-title={title}"))
            .args(["--demuxer=rawaudio", "/dev/zero"])
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for MediaProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn snapshot(rx: &Receiver<Vec<Player>>, ready: impl Fn(&[Player]) -> bool) -> Vec<Player> {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let players = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if ready(&players) {
            return players;
        }
    }
}

fn private_bus(test: &str) -> bool {
    if std::env::var_os("WAYBAR_TEST_MEDIA_BUS").is_some() {
        return true;
    }
    let status = Command::new("dbus-run-session")
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", test])
        .env("WAYBAR_TEST_MEDIA_BUS", "1")
        .status()
        .unwrap();
    assert!(status.success());
    false
}

#[test]
#[ignore = "需要 dbus-run-session、mpv 和 mpv-mpris"]
fn independent_players_follow_dbus_events() {
    if !private_bus("independent_players_follow_dbus_events") {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let _monitor = MediaMonitor::start(move |items| tx.send(items).is_ok());
    snapshot(&rx, |items| items.is_empty());
    let first = MediaProcess::paused_mpv("第一路");
    let one = snapshot(&rx, |items| items.len() == 1 && items[0].title == "第一路");
    assert_eq!(bar(&sources(&one, &[]), false)["text"], "󰝚");
    let second = MediaProcess::paused_mpv("第二路 <测试> & 音频");
    let two = snapshot(&rx, |items| {
        items.len() == 2 && items[1].title == "第二路 <测试> & 音频"
    });
    let items = sources(&two, &[]);
    assert_eq!(items[0].target(), Source::Player(&one[0]).target());
    assert_ne!(items[0].target(), items[1].target());
    assert_eq!(two[0].app, two[1].app);
    let active = bar(&items, true);
    assert_eq!(active["text"], "󰝚");
    assert_eq!(active["tooltip"], "");
    assert_eq!(active["class"], serde_json::json!(["active", "paused"]));
    assert!(items.iter().all(|s| !s.playing()));
    let play = items[1].action(Transport::PlayPause).unwrap();
    assert!(play.run());
    let playing = snapshot(&rx, |items| items.len() == 2 && items[1].playing);
    assert!(!playing[0].playing);
    assert_eq!(
        bar(&sources(&playing, &[]), true)["class"],
        serde_json::json!(["active"])
    );
    assert_eq!(playing[1].owner, two[1].owner);
    assert_eq!(
        media_bar_action(&playing, Transport::PlayPause)
            .unwrap()
            .target(),
        play.target()
    );
    drop(second);
    let remaining = snapshot(&rx, |items| items.len() == 1);
    assert_eq!(remaining[0].owner, one[0].owner);
    assert!(!play.run());
    drop(first);
    snapshot(&rx, |items| items.is_empty());
}

#[test]
#[ignore = "需要 pacat、pactl 和可用的 PulseAudio 服务"]
fn playback_streams_keep_their_own_titles_and_share_one_music_icon() {
    let titles = ["青海湖 · 山川与四季", "夜航电台｜城市声音特别节目"];
    let clients = titles.map(|title| {
        MediaProcess(
            Command::new("pacat")
                .args([
                    "--playback",
                    "--raw",
                    "--volume=0",
                    "--client-name=媒体面板测试",
                ])
                .arg(format!("--stream-name={title}"))
                .arg("/dev/zero")
                .spawn()
                .unwrap(),
        )
    });
    let deadline = Instant::now() + Duration::from_secs(4);
    let streams = loop {
        let mut streams = query_audio_snapshot().streams;
        streams.retain(|stream| clients.iter().any(|child| stream.pid == Some(child.0.id())));
        if streams.len() == clients.len() {
            break streams;
        }
        assert!(Instant::now() < deadline, "未找到测试音频流");
        std::thread::sleep(Duration::from_millis(80));
    };
    let names = stream_titles(&[], &streams);
    let items = sources(&[], &streams);
    assert_eq!(items.len(), clients.len());
    for (index, client) in clients.iter().enumerate() {
        let row = streams
            .iter()
            .position(|s| s.pid == Some(client.0.id()))
            .unwrap();
        assert_eq!(names[row], titles[index]);
        assert_eq!(items[row].title(), titles[index]);
        assert_eq!(items[row].target(), Target::Stream(streams[row].id));
    }
    let single = bar(&items[..1], false);
    let multiple = bar(&items, true);
    assert_eq!(single["text"], "󰝚");
    assert_eq!(multiple["text"], single["text"]);
    assert_eq!(multiple["tooltip"], "");
    assert_eq!(multiple["class"], serde_json::json!(["active"]));
}

struct BrowserProfile(PathBuf);

impl Drop for BrowserProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn browser_stream(page: &str, corked: bool) -> AudioStream {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(stream) = query_audio_snapshot()
            .streams
            .into_iter()
            .find(|s| s.media_name == page && s.corked == corked)
        {
            return stream;
        }
        assert!(Instant::now() < deadline, "未收到 Firefox 音频流状态");
        std::thread::sleep(Duration::from_millis(40));
    }
}

struct Firefox {
    _process: MediaProcess,
    _profile: BrowserProfile,
    _monitor: MediaMonitor,
    events: Receiver<Vec<Player>>,
}

fn start_firefox(pages: &[(&str, &str)]) -> Firefox {
    let server = std::env::var("PULSE_SERVER").unwrap();
    let sink = std::env::var("PULSE_SINK").unwrap();
    let dir = std::env::temp_dir().join(format!("waybar-firefox-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let profile = BrowserProfile(dir);
    fs::write(
        profile.0.join("user.js"),
        r#"user_pref("media.autoplay.default",0);
user_pref("media.hardwaremediakeys.enabled",true);
user_pref("media.block-autoplay-until-in-foreground",false);
user_pref("browser.aboutwelcome.enabled",false);
user_pref("datareporting.policy.dataSubmissionEnabled",false);"#,
    )
    .unwrap();
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anoisesrc=r=12000:d=30:a=0.01:seed=1"
            ])
            .arg(profile.0.join("sample.flac"))
            .status()
            .unwrap()
            .success()
    );
    let (tx, rx) = mpsc::channel();
    let _monitor = MediaMonitor::start(move |items| tx.send(items).is_ok());
    let mut firefox = Command::new("firefox");
    firefox
        .env("HOME", &profile.0)
        .env("XDG_CONFIG_HOME", profile.0.join("config"))
        .env("XDG_CACHE_HOME", profile.0.join("cache"))
        .env("XDG_DATA_HOME", profile.0.join("data"))
        .env("PULSE_SERVER", server)
        .env("PULSE_SINK", sink)
        .env("NO_AT_BRIDGE", "1")
        .args(["--headless", "--offline", "--no-remote", "--profile"])
        .arg(&profile.0);
    for (index, (page, title)) in pages.iter().enumerate() {
        let path = profile.0.join(format!("page-{index}.html"));
        fs::write(
            &path,
            format!(
                r#"<!doctype html><meta charset="utf-8"><title>{page}</title>
<audio preload="auto" autoplay loop src="sample.flac"></audio>
<script>
const audio = document.querySelector("audio");
navigator.mediaSession.metadata = new MediaMetadata({{title:"{title}"}});
navigator.mediaSession.setActionHandler("play", () => {{ audio.load(); audio.play(); }});
</script>"#
            ),
        )
        .unwrap();
        firefox.arg("--new-window").arg(path);
    }
    Firefox {
        _process: MediaProcess(firefox.spawn().unwrap()),
        _profile: profile,
        _monitor,
        events: rx,
    }
}

#[test]
#[ignore = "需要 Firefox、ffmpeg、dbus-run-session 和 PULSE_SERVER、PULSE_SINK 指定的隔离空音频设备"]
fn firefox_play_pause_keeps_one_row_in_either_event_order() {
    if !private_bus("firefox_play_pause_keeps_one_row_in_either_event_order") {
        return;
    }
    let firefox = start_firefox(&[("播放页测试", "测试节目")]);
    let rx = &firefox.events;
    let playing = snapshot(rx, |items| {
        items.len() == 1 && items[0].playing && items[0].title == "测试节目"
    });
    let audible = [browser_stream("播放页测试", false)];
    assert!(
        media_bar_action(&playing, Transport::PlayPause)
            .unwrap()
            .run()
    );
    let paused = snapshot(rx, |items| items.len() == 1 && !items[0].playing);
    let silent = [browser_stream("播放页测试", true)];
    assert_eq!(audible[0].id, silent[0].id);
    let mut links = MediaLinks::default();
    let expected = Source::Player(&playing[0]).target();
    for (players, streams) in [
        (&playing, &audible),
        (&paused, &audible),
        (&paused, &silent),
        (&playing, &silent),
        (&playing, &audible),
        (&playing, &silent),
        (&paused, &silent),
        (&paused, &audible),
        (&playing, &audible),
    ] {
        links.update(players, streams);
        let items = links.sources(players, streams);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].target(), expected);
    }

    assert!(
        media_bar_action(&paused, Transport::PlayPause)
            .unwrap()
            .run()
    );
    let resumed = snapshot(rx, |items| items.len() == 1 && items[0].playing);
    let reopened = [browser_stream("播放页测试", false)];
    assert_ne!(silent[0].id, reopened[0].id);
    for gap in [false, true] {
        links.update(&paused, &silent);
        if gap {
            links.update(&paused, &[]);
        }
        for players in [&paused, &resumed] {
            links.update(players, &reopened);
            let items = links.sources(players, &reopened);
            assert_eq!(items.len(), 1, "Firefox 重建音频流时重复显示");
            assert_eq!(items[0].target(), expected);
        }
    }
}

#[test]
#[ignore = "需要 Firefox、ffmpeg、dbus-run-session 和隔离空音频设备"]
fn firefox_keeps_the_other_tab_when_a_stream_is_replaced() {
    if !private_bus("firefox_keeps_the_other_tab_when_a_stream_is_replaced") {
        return;
    }
    let firefox = start_firefox(&[("电台标签", "晚间节目"), ("视频标签", "车站纪录片")]);
    let radio = browser_stream("电台标签", false);
    let video = browser_stream("视频标签", false);
    let playing = snapshot(&firefox.events, |items| {
        items.len() == 1 && items[0].playing
    });
    assert!(
        media_bar_action(&playing, Transport::PlayPause)
            .unwrap()
            .run()
    );
    let paused = snapshot(&firefox.events, |items| {
        items.len() == 1 && !items[0].playing
    });
    let (active, other) = match paused[0].title.as_str() {
        "晚间节目" => (radio, video),
        "车站纪录片" => (video, radio),
        title => panic!("意外的媒体标题 {title}"),
    };
    let stopped = browser_stream(&active.media_name, true);
    assert_eq!(browser_stream(&other.media_name, false).id, other.id);
    assert!(
        media_bar_action(&paused, Transport::PlayPause)
            .unwrap()
            .run()
    );
    let resumed = snapshot(&firefox.events, |items| {
        items.len() == 1 && items[0].playing
    });
    let reopened = browser_stream(&active.media_name, false);
    assert_ne!(reopened.id, stopped.id);
    let initial = [other.clone(), active];
    let muted = [other.clone(), stopped];
    let during = std::slice::from_ref(&other);
    let after = [other.clone(), reopened];
    for player_first in [false, true] {
        let mut links = MediaLinks::default();
        links.update(&playing, &initial);
        if player_first {
            links.update(&paused, &initial);
        } else {
            links.update(&playing, &muted);
        }
        for (players, streams) in [
            (&paused, muted.as_slice()),
            (&paused, during),
            if player_first {
                (&resumed, during)
            } else {
                (&paused, after.as_slice())
            },
            (&resumed, after.as_slice()),
        ] {
            links.update(players, streams);
            let items = links.sources(players, streams);
            assert_eq!(items.len(), 2);
            assert!(items[1].playing());
            assert_eq!(items[1].target(), Target::Stream(other.id));
        }
    }
}
