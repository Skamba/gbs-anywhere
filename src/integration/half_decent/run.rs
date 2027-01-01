//! The task: for each brew the grinder asks for, connect to the scale, watch
//! its readings for the shot, and let go again. A connected app keeps the scale
//! from switching itself off, so it is only connected while the grinder
//! waits.

use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::TITLE;
use super::config::Config;
use super::shot::{Detector, Progress, Reading, Shot};
use crate::integration::{
    Backoff, BoxFuture, Brew, Detail, GrinderBrews, Integration, Link, tenths,
};

const MIN_BACKOFF: Duration = Duration::from_secs(2);
/// Short, so a scale switched on after the knob press is found in time.
const MAX_BACKOFF: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The scale sends 10 readings a second; this much silence means it is gone.
const SILENCE: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// The status lines, each with a key the app can translate.
fn connecting(host: &str) -> Detail {
    Detail::keyed("half_decent.connecting", format!("connecting to {host}")).var("host", host)
}

fn settling() -> Detail {
    Detail::keyed(
        "half_decent.settling",
        "grinder is waiting · waiting for a steady weight",
    )
}

fn ready() -> Detail {
    Detail::keyed(
        "half_decent.ready",
        "grinder is waiting · watching for the first drops",
    )
}

fn flowing(grams: f64) -> Detail {
    let grams = tenths(grams);
    Detail::keyed("half_decent.flowing", format!("flowing · {grams:.1} g")).var("weight_g", grams)
}

/// When the scale could not be reached at startup. It may be on by now.
fn away() -> Detail {
    Detail::keyed(
        "half_decent.away",
        "not reached at startup; tried again at each shot",
    )
}

/// The integration. See the module docs.
pub(crate) struct HalfDecent {
    pub(crate) cfg: Config,
}

impl Integration for HalfDecent {
    fn run(self: Box<Self>, link: Link) -> BoxFuture {
        Box::pin(run(link, self.cfg))
    }
}

/// A message from the scale, as far as this integration cares.
#[derive(Debug, PartialEq)]
pub(crate) enum FromScale {
    /// A weight reading (these have no `type`).
    Reading(Reading),
    /// The firmware version, from the answer to `status`.
    Firmware(String),
    Other,
}

#[derive(Deserialize)]
struct Wire {
    #[serde(rename = "type")]
    kind: Option<String>,
    grams: Option<f64>,
    ms: Option<u64>,
    firmware_version: Option<String>,
}

pub(crate) fn parse(text: &str) -> FromScale {
    let Ok(w) = serde_json::from_str::<Wire>(text) else {
        return FromScale::Other;
    };
    match (w.kind, w.grams, w.ms, w.firmware_version) {
        (None, Some(grams), Some(ms), _) if grams.is_finite() => {
            FromScale::Reading(Reading { ms, grams })
        }
        (Some(_), _, _, Some(fw)) => {
            // Shown on the card and logged: one line, and short.
            let fw = fw.trim_start_matches("FW:").trim();
            FromScale::Firmware(crate::server::logbook::printable(fw, 32))
        }
        _ => FromScale::Other,
    }
}

/// `last shot: 25.1 s, 38.0 g`.
fn idle_line(last: Option<Shot>) -> Detail {
    let Some(s) = last else {
        return Detail::keyed("half_decent.idle", "ready for the next shot");
    };
    let (time, grams) = (tenths(s.time.as_secs_f64()), tenths(s.grams));
    Detail::keyed(
        "half_decent.last_shot",
        format!("last shot: {time:.1} s, {grams:.1} g"),
    )
    .var("time_ms", (time * 1000.0).round() as u64)
    .var("weight_g", grams)
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The grinder's recipe weight, which tells a pause from the end of a shot.
fn recipe_weight(link: &Link) -> Option<f64> {
    link.server.with(|m, _| m.recipe_weight_g())
}

async fn run(link: Link, cfg: Config) {
    let mut last = None;
    link.status.subject(&cfg.host);
    // Subscribe first, so no knob press slips by.
    let mut brews = link.grinder_brews();
    if link.waiting_brew().is_none() {
        link.status.starting(connecting(&cfg.host));
        match first_look(&link, &cfg).await {
            Ok(()) => link.status.connected(idle_line(last)),
            Err(e) => {
                tracing::info!("{TITLE}: {e:#}");
                link.status.connected(away());
            }
        }
    }
    loop {
        // A press seen now, not one already waiting: the cup is on and the
        // shot has not started, so the scale can be tared.
        let fresh = link.waiting_brew().is_none();
        let Some(next) = brews.next().await else {
            return;
        };
        if !brew(&link, &cfg, &mut brews, next, fresh, &mut last).await {
            return;
        }
    }
}

/// Connects once, to check the address and show the firmware version, then
/// lets go so the scale can still switch itself off.
async fn first_look(link: &Link, cfg: &Config) -> anyhow::Result<()> {
    let mut ws = connect(&cfg.host).await?;
    let firmware = tokio::time::timeout(SILENCE, async {
        while let Some(Ok(msg)) = ws.next().await {
            if let Message::Text(t) = msg
                && let FromScale::Firmware(fw) = parse(&t)
            {
                return Some(fw);
            }
        }
        None
    })
    .await;
    close(ws).await;
    let Ok(Some(fw)) = firmware else {
        bail!("the scale at {} did not answer", cfg.host);
    };
    tracing::info!("{TITLE}: found the scale at {}, firmware {fw}", cfg.host);
    link.status.subject(format!("{} · v{fw}", cfg.host));
    Ok(())
}

/// Watches one brew: connects, retrying while the grinder waits for it, and
/// lets go of the scale once the shot is reported or the grinder stops
/// waiting. `false` once the server is gone.
async fn brew(
    link: &Link,
    cfg: &Config,
    brews: &mut GrinderBrews,
    mut brew: Brew,
    mut tare: bool,
    last: &mut Option<Shot>,
) -> bool {
    let mut backoff = Backoff::new(MIN_BACKOFF, MAX_BACKOFF);
    loop {
        link.status.starting(connecting(&cfg.host));
        let result = match connect(&cfg.host).await {
            Ok(ws) => watch(link, cfg, ws, brews, &mut brew, tare, last).await,
            Err(e) => Err(e),
        };
        match result {
            Ok(true) => {
                link.status.connected(idle_line(*last));
                return true;
            }
            // The server is shutting down.
            Ok(false) => return false,
            Err(e) => {
                tracing::warn!("{TITLE}: {e:#}");
                link.status.error(format!("{e:#}"));
            }
        }
        // Once the shot may be running, a tare would hide coffee.
        tare = false;
        backoff.retry(TITLE).await;
        if !link.waits_for(brew) {
            link.status.connected(idle_line(*last));
            return true;
        }
    }
}

/// Largest message taken from the scale.
const MAX_MESSAGE_BYTES: usize = 64 * 1024;

async fn connect(host: &str) -> anyhow::Result<Socket> {
    let url = format!("ws://{host}/snapshot");
    // Readings are a few dozen bytes; a host that sends more is not the scale.
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let connect = tokio_tungstenite::connect_async_with_config(url, Some(config), false);
    let (mut ws, _) = tokio::time::timeout(CONNECT_TIMEOUT, connect)
        .await
        .map_err(|_| anyhow!("no answer"))
        .and_then(|r| r.map_err(anyhow::Error::from))
        .with_context(|| {
            format!(
                "could not reach the scale at {host}; is it on, with WiFi on in its \
                 Setup > Connections menu?"
            )
        })?;
    ws.send(Message::text(r#"{"rate_hz":10}"#))
        .await
        .context("could not ask the scale for 10 readings a second")?;
    ws.send(Message::text("status"))
        .await
        .context("could not ask the scale for its status")?;
    Ok(ws)
}

/// Says goodbye to the scale. A scale that is already gone is fine.
async fn close(mut ws: Socket) {
    let _ = tokio::time::timeout(CLOSE_TIMEOUT, ws.close(None)).await;
}

async fn send_tare(ws: &mut Socket) -> anyhow::Result<()> {
    tracing::info!("{TITLE}: grinder is waiting, taring the scale");
    ws.send(Message::text(r#"{"command":"tare"}"#))
        .await
        .context("could not tare the scale")
}

/// Reads the scale for `brew`, tared first if `tare`. `Ok(true)` once the
/// shot is reported or the grinder stops waiting for it, `Ok(false)` when
/// the server is gone; either way the connection is closed. An error when
/// the connection fails. A new brew that starts meanwhile takes its place.
async fn watch(
    link: &Link,
    cfg: &Config,
    mut ws: Socket,
    brews: &mut GrinderBrews,
    brew: &mut Brew,
    tare: bool,
    last: &mut Option<Shot>,
) -> anyhow::Result<bool> {
    let mut detector = if tare {
        send_tare(&mut ws).await?;
        Detector::after_tare()
    } else {
        // Pressed while the scale was away: the shot may already be running.
        Detector::untared()
    }
    .expecting(recipe_weight(link));
    link.status.watching(settling());
    // Readings must keep coming: other messages don't count.
    let mut silent_from = tokio::time::Instant::now() + SILENCE;
    // Coffee may be running, for the brew before this one if a new one
    // starts, until the weight is steady.
    let mut pouring = !tare;
    let ended = loop {
        let text = tokio::select! {
            next = brews.next() => {
                let Some(next) = next else {
                    break false;
                };
                // Pressed again, or ground again: a new brew. A shot still
                // running is not its, so that one has to end first.
                *brew = next;
                detector = if pouring {
                    Detector::untared()
                } else {
                    send_tare(&mut ws).await?;
                    Detector::after_tare()
                }
                .expecting(recipe_weight(link));
                link.status.watching(settling());
                continue;
            }
            msg = tokio::time::timeout_at(silent_from, ws.next()) => match msg {
                Err(_) => bail!("the scale stopped sending readings"),
                Ok(None) | Ok(Some(Ok(Message::Close(_)))) => {
                    bail!("the scale closed the connection")
                }
                Ok(Some(Err(e))) => {
                    return Err(e).context("lost the connection to the scale");
                }
                Ok(Some(Ok(Message::Text(t)))) => Some(t),
                Ok(Some(Ok(_))) => None,
            },
        };
        if !link.waits_for(*brew) {
            // Typed on the phone, aborted or timed out.
            break true;
        }
        let r = match text.as_deref().map(parse) {
            Some(FromScale::Reading(r)) => r,
            Some(FromScale::Firmware(fw)) => {
                link.status.subject(format!("{} · v{fw}", cfg.host));
                continue;
            }
            Some(FromScale::Other) | None => continue,
        };
        silent_from = tokio::time::Instant::now() + SILENCE;
        let progress = detector.push(r);
        match progress {
            Progress::Flowing { .. } => pouring = true,
            Progress::Ready | Progress::Done(_) => pouring = false,
            Progress::Settling => {}
        }
        match progress {
            Progress::Settling => link.status.watching(settling()),
            Progress::Ready => link.status.watching(ready()),
            Progress::Flowing { grams } => link.status.watching(flowing(grams)),
            Progress::Done(shot) => {
                link.report(
                    *brew,
                    shot.time,
                    Some((shot.grams, "weighed by the scale".to_owned())),
                );
                *last = Some(shot);
                break true;
            }
        }
    };
    close(ws).await;
    Ok(ended)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Instant;

    use futures_util::{SinkExt, StreamExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::tungstenite::Message;

    use super::*;
    use crate::integration::half_decent::shot::synth::{espresso, readings};
    use crate::integration::{Health, Status};
    use crate::protocol::{GrindResult, MachineConfig};
    use crate::server::Server;

    #[test]
    fn parses_what_the_scale_sends() {
        assert_eq!(
            parse(r#"{"grams":25.66,"ms":12345}"#),
            FromScale::Reading(Reading {
                ms: 12345,
                grams: 25.66
            })
        );
        assert_eq!(
            parse(
                r#"{"type":"status","status":"ok","firmware_version":"FW: 3.1.14","grams":0.00,"ms":68898}"#
            ),
            FromScale::Firmware("3.1.14".into())
        );
        assert_eq!(
            parse(r#"{"type":"rate","status":"ok","hz":10}"#),
            FromScale::Other
        );
        assert_eq!(parse("not json"), FromScale::Other);
        assert_eq!(parse(r#"{"grams":1.0}"#), FromScale::Other);
        // A version that would make a log line of its own, or fill the card.
        let FromScale::Firmware(fw) = parse(&format!(
            r#"{{"type":"status","firmware_version":"FW: 3.1\nWARN forged{}"}}"#,
            "x".repeat(1000)
        )) else {
            panic!("a firmware version");
        };
        assert!(!fw.contains('\n'), "{fw}");
        assert!(fw.chars().count() <= 40, "{fw}");
    }

    fn reading(ms: u64, grams: f64) -> Message {
        Message::text(format!(r#"{{"grams":{grams:.2},"ms":{ms}}}"#))
    }

    /// What the fake scale saw, and when to pour.
    #[derive(Default)]
    struct Fake {
        /// Connections accepted so far, and how many are open now.
        connects: AtomicU32,
        open: AtomicU32,
        /// Whether a tare came.
        tared: AtomicBool,
        /// Set to pour the shot on the open connection.
        go: AtomicBool,
        /// Pour only from this far into the shot: the scale was found late.
        late_s: AtomicU32,
        /// Pour at 1 g/s for 36 s rather than at 2 g/s for 18 s.
        slow: AtomicBool,
        /// Hold the pour at 8 g.
        pause: AtomicBool,
        /// The whole shot has been sent.
        poured: AtomicBool,
    }

    /// A scale on a local port with a 150 g cup on it. Each connection gets
    /// the firmware version, then readings: 150 g until a tare, 0 g after.
    /// Once `go` is set: an 18 s shot at 2 g/s all at once, then the cup's
    /// final weight.
    async fn fake_scale(listener: TcpListener, fake: Arc<Fake>) {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            fake.connects.fetch_add(1, Ordering::SeqCst);
            fake.open.fetch_add(1, Ordering::SeqCst);
            let fake = fake.clone();
            tokio::spawn(async move {
                serve(tcp, &fake).await;
                fake.open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }

    async fn serve(tcp: TcpStream, fake: &Fake) {
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let first = ws.next().await.unwrap().unwrap();
        assert_eq!(first.to_text().unwrap(), r#"{"rate_hz":10}"#);
        let status = r#"{"type":"status","status":"ok","firmware_version":"FW: 3.1.14"}"#;
        if ws.send(Message::text(status)).await.is_err() {
            return;
        }
        let mut ms = 60_000;
        let mut poured = None;
        loop {
            tokio::select! {
                msg = ws.next() => match msg {
                    Some(Ok(Message::Text(t))) => {
                        if t.as_str() == r#"{"command":"tare"}"# {
                            fake.tared.store(true, Ordering::SeqCst);
                        }
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                },
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    if fake.go.load(Ordering::SeqCst) && poured.is_none() {
                        // Untared, the cup still weighs.
                        let cup = if fake.tared.load(Ordering::SeqCst) { 0.0 } else { 150.0 };
                        let late = f64::from(fake.late_s.load(Ordering::SeqCst));
                        let (flow_s, rate) = if fake.slow.load(Ordering::SeqCst) {
                            (36.0, 1.0)
                        } else {
                            (18.0, 2.0)
                        };
                        let shot = readings(ms + 100, 50.0 - late, |t| {
                            cup + espresso(t + late, flow_s, rate)
                        });
                        for r in shot {
                            while r.grams > 8.0 && fake.pause.load(Ordering::SeqCst) {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                            if ws.send(reading(r.ms, r.grams)).await.is_err() {
                                return;
                            }
                            (ms, poured) = (r.ms, Some(r.grams));
                        }
                        fake.poured.store(true, Ordering::SeqCst);
                        continue;
                    }
                    ms += 100;
                    let g = match poured {
                        Some(g) => g,
                        None if fake.tared.load(Ordering::SeqCst) => 0.0,
                        None => 150.0,
                    };
                    if ws.send(reading(ms, g)).await.is_err() {
                        return;
                    }
                }
            }
        }
    }

    async fn wait_for(what: &str, cond: impl Fn() -> bool) {
        for _ in 0..250 {
            if cond() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("timed out waiting for {what}");
    }

    fn link() -> Link {
        Link {
            server: Server::new(MachineConfig::default()),
            status: Status::new("half_decent", "half_decent", TITLE),
        }
    }

    fn knob_press(link: &Link) {
        let later = Instant::now() + Duration::from_secs(30);
        link.server.with(|m, _| m.on_start_request(later, Some(9)));
    }

    /// A fake scale and the integration reading it, idle and disconnected
    /// after its first look at the scale.
    async fn start() -> (Link, String, Arc<Fake>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let fake = Arc::new(Fake::default());
        tokio::spawn(fake_scale(listener, fake.clone()));
        let l = link();
        tokio::spawn(run(l.clone(), Config { host: host.clone() }));
        wait_for("connected", || {
            l.status.snapshot().health == Health::Connected
        })
        .await;
        wait_for("the first look to end", || {
            fake.connects.load(Ordering::SeqCst) == 1 && fake.open.load(Ordering::SeqCst) == 0
        })
        .await;
        (l, host, fake)
    }

    #[tokio::test]
    async fn a_grind_during_the_shot_does_not_get_the_rest_of_it() {
        let (l, _, fake) = start().await;
        l.server.with(|m, _| m.set_shot_without_knob(true));
        let grind = || {
            let result = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT": 36}"#).unwrap();
            l.server.with(|m, now| m.on_grind_result(now, result));
        };
        let key = || l.status.snapshot().detail_key;
        grind();
        wait_for("the tare", || fake.tared.load(Ordering::SeqCst)).await;
        // A slow shot: the scale could take its flow for a steady cup.
        fake.slow.store(true, Ordering::SeqCst);
        fake.pause.store(true, Ordering::SeqCst);
        fake.go.store(true, Ordering::SeqCst);
        wait_for("coffee", || key() == Some("half_decent.flowing")).await;
        grind();
        wait_for("the new brew", || key() == Some("half_decent.settling")).await;
        // And once more, before the weight is steady.
        grind();
        fake.pause.store(false, Ordering::SeqCst);
        wait_for("the end of the pour", || fake.poured.load(Ordering::SeqCst)).await;
        wait_for("the next shot", || key() == Some("half_decent.ready")).await;
        assert_eq!(l.status.snapshot().reports, 0);
    }

    #[tokio::test]
    async fn reports_a_shot_from_a_fake_scale() {
        let (l, host, fake) = start().await;
        assert!(
            !fake.tared.load(Ordering::SeqCst),
            "no tare before the knob press"
        );
        // Short enough to fit the card at phone width.
        assert_eq!(l.status.snapshot().subject, format!("{host} · v3.1.14"));
        knob_press(&l);
        wait_for("the tare", || fake.tared.load(Ordering::SeqCst)).await;
        fake.go.store(true, Ordering::SeqCst);
        wait_for("the report", || l.status.snapshot().reports == 1).await;

        let shot = l.status.snapshot().last_report.unwrap();
        assert!((i64::from(shot.time_ms) - 18_000).abs() <= 400, "{shot:?}");
        assert!((shot.weight_g - 36.3).abs() <= 0.4, "{shot:?}");
        let snap = l.status.snapshot();
        assert_eq!(snap.health, Health::Connected);
        assert!(snap.detail.starts_with("last shot: "), "{}", snap.detail);
        // The same numbers for the app's own wording, as reported.
        assert_eq!(snap.detail_key, Some("half_decent.last_shot"));
        let time_ms = snap.detail_vars["time_ms"].as_f64().unwrap();
        assert!(
            (time_ms - f64::from(shot.time_ms)).abs() < 50.0,
            "{time_ms}"
        );
        assert!(snap.detail_vars["weight_g"].as_f64().unwrap() > 30.0);
    }

    #[test]
    fn status_lines_carry_a_key_and_their_numbers() {
        let status = Status::new("half_decent", "half_decent", TITLE);
        let shown = |line: Detail| {
            status.watching(line);
            status.snapshot()
        };
        let snap = shown(flowing(12.345));
        assert_eq!(snap.detail, "flowing · 12.3 g");
        assert_eq!(snap.detail_key, Some("half_decent.flowing"));
        assert_eq!(snap.detail_vars["weight_g"], 12.3);

        let snap = shown(connecting("192.168.1.30"));
        assert_eq!(snap.detail, "connecting to 192.168.1.30");
        assert_eq!(snap.detail_key, Some("half_decent.connecting"));
        assert_eq!(snap.detail_vars["host"], "192.168.1.30");

        let shot = Shot {
            time: Duration::from_millis(25_140),
            grams: 38.04,
        };
        let snap = shown(idle_line(Some(shot)));
        assert_eq!(snap.detail, "last shot: 25.1 s, 38.0 g");
        assert_eq!(
            serde_json::Value::Object(snap.detail_vars),
            serde_json::json!({"time_ms": 25_100, "weight_g": 38.0})
        );
        assert_eq!(shown(idle_line(None)).detail_key, Some("half_decent.idle"));
        for (line, key) in [
            (settling(), "half_decent.settling"),
            (ready(), "half_decent.ready"),
            (away(), "half_decent.away"),
        ] {
            let snap = shown(line);
            assert_eq!(snap.detail_key, Some(key));
            assert!(snap.detail_vars.is_empty(), "{key}");
        }
    }

    #[tokio::test]
    async fn the_scale_is_only_connected_while_the_grinder_waits() {
        // Connected apps keep the scale from switching itself off.
        let (l, _, fake) = start().await;
        knob_press(&l);
        wait_for("the tare", || fake.tared.load(Ordering::SeqCst)).await;
        assert_eq!(fake.open.load(Ordering::SeqCst), 1);
        fake.go.store(true, Ordering::SeqCst);
        wait_for("the report", || l.status.snapshot().reports == 1).await;
        wait_for("the connection to close", || {
            fake.open.load(Ordering::SeqCst) == 0
        })
        .await;
        assert_eq!(fake.connects.load(Ordering::SeqCst), 2);
        assert_eq!(l.status.snapshot().health, Health::Connected);
    }

    #[tokio::test]
    async fn a_scale_not_found_at_startup_is_not_an_error() {
        // A port nothing listens on.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        drop(listener);
        let l = link();
        tokio::spawn(run(l.clone(), Config { host }));
        wait_for("ready", || l.status.snapshot().health == Health::Connected).await;
        // The scale may be on by now: say what happened, not what it is doing.
        let snap = l.status.snapshot();
        let detail = snap.detail;
        assert!(detail.contains("at startup"), "{detail}");
        assert!(!detail.contains("off"), "{detail}");
        assert_eq!(snap.detail_key, Some("half_decent.away"));
    }

    #[tokio::test]
    async fn a_knob_press_before_the_scale_connects_is_watched() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let fake = Arc::new(Fake::default());
        let l = link();
        // The knob is pressed while the scale is still asleep.
        knob_press(&l);
        tokio::spawn(fake_scale(listener, fake.clone()));
        tokio::spawn(run(l.clone(), Config { host }));

        // Untared, it measures only from a weight steady for 3 s.
        wait_for("ready", || {
            l.status.snapshot().detail_key == Some("half_decent.ready")
        })
        .await;
        fake.go.store(true, Ordering::SeqCst);
        wait_for("the report", || l.status.snapshot().reports == 1).await;
        // Coffee may already be in the cup: no tare this late.
        assert!(!fake.tared.load(Ordering::SeqCst));
        let shot = l.status.snapshot().last_report.unwrap();
        assert!((i64::from(shot.time_ms) - 18_000).abs() <= 400, "{shot:?}");
    }

    #[tokio::test]
    async fn a_scale_found_during_the_shot_reports_no_part_of_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let fake = Arc::new(Fake::default());
        // 8 s into the shot, flowing at 1 g/s, when the scale is found.
        fake.late_s.store(8, Ordering::SeqCst);
        fake.slow.store(true, Ordering::SeqCst);
        fake.go.store(true, Ordering::SeqCst);
        let l = link();
        knob_press(&l);
        tokio::spawn(fake_scale(listener, fake.clone()));
        tokio::spawn(run(l.clone(), Config { host }));
        wait_for("the pour", || fake.poured.load(Ordering::SeqCst)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(l.status.snapshot().reports, 0, "the rest is not the shot");
    }

    #[tokio::test]
    async fn the_watch_ends_with_the_brew_whatever_the_scale_sends() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let open = Arc::new(AtomicU32::new(0));
        let count = open.clone();
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            count.fetch_add(1, Ordering::SeqCst);
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            // Set up, a few readings, then only pings.
            for _ in 0..2 {
                let _ = ws.next().await;
            }
            for ms in 0..5 {
                let _ = ws.send(reading(ms * 100 + 100, 0.0)).await;
            }
            loop {
                tokio::select! {
                    msg = ws.next() => match msg {
                        Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                        _ => {}
                    },
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        if ws.send(Message::Ping(Vec::new().into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
            count.fetch_sub(1, Ordering::SeqCst);
        });
        let l = link();
        knob_press(&l);
        tokio::spawn(run(l.clone(), Config { host }));
        wait_for("connected", || open.load(Ordering::SeqCst) == 1).await;
        // Typed on the phone: the scale is let go at its next message.
        let brew = l.waiting_brew().unwrap();
        l.report(brew, Duration::from_secs(25), Some((38.0, "typed".into())));
        wait_for("the connection to close", || {
            open.load(Ordering::SeqCst) == 0
        })
        .await;
        assert_eq!(l.status.snapshot().health, Health::Connected);
    }

    #[tokio::test]
    async fn typed_shot_stops_the_watch() {
        let (l, _, fake) = start().await;
        knob_press(&l);
        wait_for("the tare", || fake.tared.load(Ordering::SeqCst)).await;
        // Someone typed the shot on the phone first.
        let brew = l.waiting_brew().unwrap();
        l.report(brew, Duration::from_secs(25), Some((38.0, "typed".into())));
        wait_for("the connection to close", || {
            fake.open.load(Ordering::SeqCst) == 0
        })
        .await;
        fake.go.store(true, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let snap = l.status.snapshot();
        assert_eq!(snap.reports, 1, "only the typed one");
        assert_eq!(snap.health, Health::Connected);
    }

    #[tokio::test]
    async fn a_closed_connection_is_an_error_and_retried() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let accepts = Arc::new(AtomicU32::new(0));
        let count = accepts.clone();
        tokio::spawn(async move {
            loop {
                let (tcp, _) = listener.accept().await.unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
                // Connected and set up (rate, status), then the scale goes.
                for _ in 0..2 {
                    let _ = ws.next().await;
                }
                let _ = ws.close(None).await;
            }
        });
        let l = link();
        knob_press(&l);
        tokio::spawn(run(l.clone(), Config { host: host.clone() }));
        wait_for("an error", || l.status.snapshot().health == Health::Failing).await;
        let err = l.status.snapshot().last_error.unwrap();
        assert!(err.contains("closed the connection"), "{err}");
        // MIN_BACKOFF later it tries again.
        wait_for("a second attempt", || accepts.load(Ordering::SeqCst) >= 2).await;

        // Once the grinder stops waiting, it stops trying.
        let brew = l.waiting_brew().unwrap();
        l.report(brew, Duration::from_secs(25), Some((38.0, "typed".into())));
        wait_for("idle", || l.status.snapshot().health == Health::Connected).await;
        let tries = accepts.load(Ordering::SeqCst);
        tokio::time::sleep(MIN_BACKOFF + Duration::from_millis(500)).await;
        assert_eq!(accepts.load(Ordering::SeqCst), tries);
    }
}
