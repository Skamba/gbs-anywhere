//! The machine side of a shot a person runs. It answers the grinder's mako polls and
//! walks the states the grinder needs to count a shot, while a human (or an
//! app) does the real brewing and reports time and weight:
//!
//! ```text
//! Ready (ON)
//!   | grinder posts scripts/execute {"ID":9}  (E64 WS: knob press after a grind)
//!   | or on_brew_job                          (E65/E80: a Grind-by-Sync grind)
//!   v                                          -> tell the human "start the shot"
//! Running (ACTIVE SERVING, time rising)
//!   | report_shot(time, weight)                -> the human's numbers
//!   v
//! Finishing (ACTIVE FINISHING, final time)     -> grinder takes the result here
//!   | after `finishing_hold`, and for an E64 WS once one of its
//!   | polls has seen it (at most `UNSEEN_HOLD` longer)
//!   v
//! Ready (ON)
//! ```
//!
//! With `MachineConfig::shot_without_knob` (experimental, E64 WS) the shot
//! starts when the grind ends. The grinder sees the machine stay `ON` while
//! it runs, then `ACTIVE FINISHING` with the result: `ACTIVE SERVING` without
//! a knob press would make it a flush. A knob press after all turns it into
//! the shot above.
//!
//! No I/O and no clock of its own: every call takes the current `Instant`, so
//! it runs the same in a server, an app, or a test.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    EXTRACTION_STATUS_BREWING, EXTRACTION_STATUS_FINISHED, EXTRACTION_STATUS_IDLE,
    EXTRACTION_STATUS_USER_ABORT, GrindResult, MAX_EXTRACTION_TIME_MS, MAX_OFF_TARGET_MS,
    MAX_WIFI_SHOT_MS, MIN_EXTRACTION_TIME_MS, MachineIdentity, MachineStatus, MakoState,
};

/// Tunables, shown as `machine.config` in `GET /api/state`.
#[derive(Debug, Clone)]
pub struct MachineConfig {
    pub identity: MachineIdentity,
    /// How long `ACTIVE FINISHING` is shown before going back to `ON` (for
    /// an E64 WS that polls, also until a poll has seen it; see `Phase`).
    /// The E64 WS takes the result only from a poll that sees it, so this is
    /// [`MIN_FINISHING_HOLD`] to [`MAX_FINISHING_HOLD`] (`--finishing-hold-s`
    /// checks it).
    ///
    /// [`MIN_FINISHING_HOLD`]: super::MIN_FINISHING_HOLD
    /// [`MAX_FINISHING_HOLD`]: super::MAX_FINISHING_HOLD
    pub finishing_hold: Duration,
    /// The shot window: a shot with no reported result is aborted after this
    /// long. `None` for no limit, sent as 0 as in the settings.
    pub shot_window: Option<Duration>,
    /// Experimental: an E64 WS grind starts the shot by itself, without the
    /// knob press.
    pub shot_without_knob: bool,
}

/// How long after a grind an E64 WS still takes a shot for it.
const E64_KEEPS_GRIND: Duration = Duration::from_secs(300);

/// The longest a shot without the knob press waits for its result: within
/// `E64_KEEPS_GRIND`, with time left for the grinder to fetch it.
pub(crate) const MAX_WITHOUT_KNOB: Duration = Duration::from_secs(290);

/// How long a shot without the knob press waits for its result: the shot
/// window, but no longer than [`MAX_WITHOUT_KNOB`].
pub(crate) fn window_without_knob(shot_window: Option<Duration>) -> Duration {
    shot_window.map_or(MAX_WITHOUT_KNOB, |w| w.min(MAX_WITHOUT_KNOB))
}

impl Serialize for MachineConfig {
    /// With the fixed values next to the tunables, as the API has always
    /// shown them: the machine serves a start request at once, and the
    /// extraction status it sends.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Shown<'a> {
            identity: &'a MachineIdentity,
            finishing_hold_s: f64,
            shot_window_s: u64,
            shot_without_knob: bool,
            serve_on_start_request: bool,
            extraction_status_idle: i64,
            extraction_status_brewing: i64,
            extraction_status_finished: i64,
        }
        Shown {
            identity: &self.identity,
            finishing_hold_s: self.finishing_hold.as_secs_f64(),
            shot_window_s: self.shot_window.map_or(0, |d| d.as_secs()),
            shot_without_knob: self.shot_without_knob,
            serve_on_start_request: true,
            extraction_status_idle: EXTRACTION_STATUS_IDLE,
            extraction_status_brewing: EXTRACTION_STATUS_BREWING,
            extraction_status_finished: EXTRACTION_STATUS_FINISHED,
        }
        .serialize(s)
    }
}

impl Default for MachineConfig {
    fn default() -> Self {
        Self {
            identity: MachineIdentity::default(),
            finishing_hold: Duration::from_secs(6),
            shot_window: Some(Duration::from_secs(180)),
            shot_without_knob: false,
        }
    }
}

/// The measured numbers of one shot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ShotResult {
    pub time_ms: u32,
    /// The weight in the cup. Sent as `PU_SENS_FLOW_METER_VOLUME`, a volume
    /// in ml: 1 g ≈ 1 ml is the working assumption.
    pub weight_g: f64,
}

impl ShotResult {
    /// Longest shot time a person can enter. Well past the grinder's 80 s, so
    /// a slow shot still reaches it (and is skipped there); more is a typo.
    pub(crate) const MAX_TIME: Duration = Duration::from_secs(600);

    /// Heaviest shot weight in grams, as an E65/E80 takes it (5 kg); more is
    /// a typo or a scale fault.
    pub const MAX_WEIGHT_G: f64 = 5000.0;

    /// A typed shot time in seconds, or `None` unless it is a number from 0
    /// to `Self::MAX_TIME`.
    pub fn time_from_secs(s: f64) -> Option<Duration> {
        (0.0..=Self::MAX_TIME.as_secs_f64())
            .contains(&s)
            .then(|| Duration::from_secs_f64(s))
    }

    /// From what a person reads off a timer and a scale.
    pub fn new(time: Duration, weight_g: f64) -> Self {
        Self {
            time_ms: u32::try_from(time.as_millis()).unwrap_or(u32::MAX),
            weight_g,
        }
    }
}

/// The shot times the grinder adjusts from: over `min_ms`, up to `max_ms`
/// (`grinder_range` in `GET /api/state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct GrinderRange {
    pub(crate) min_ms: u32,
    pub(crate) max_ms: u32,
}

impl GrinderRange {
    /// The E64 WS's: over 10 s ([`MIN_EXTRACTION_TIME_MS`]), up to 80 s
    /// ([`MAX_EXTRACTION_TIME_MS`]).
    pub(crate) const E64: Self = Self {
        min_ms: MIN_EXTRACTION_TIME_MS,
        max_ms: MAX_EXTRACTION_TIME_MS,
    };

    /// An E65/E80 GbS's, for a brew job that aims for `target_ms`: within
    /// 15 s of it ([`MAX_OFF_TARGET_MS`]), but never down to 10 s
    /// ([`MIN_EXTRACTION_TIME_MS`]) nor over the longest time it can take
    /// ([`MAX_WIFI_SHOT_MS`]).
    pub(crate) fn around(target_ms: u32) -> Self {
        let max_ms = target_ms
            .saturating_add(MAX_OFF_TARGET_MS)
            .min(MAX_WIFI_SHOT_MS);
        Self {
            min_ms: target_ms
                .saturating_sub(MAX_OFF_TARGET_MS)
                .clamp(MIN_EXTRACTION_TIME_MS, max_ms),
            max_ms,
        }
    }

    /// Whether the grinder adjusts from a shot of `time_ms`.
    pub(crate) fn contains(self, time_ms: u32) -> bool {
        time_ms > self.min_ms && time_ms <= self.max_ms
    }
}

/// Where the machine is in a shot (`shot` in `GET /api/state`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub(crate) enum Phase {
    Ready,
    Running {
        #[serde(skip)]
        since: Instant,
        /// `true` if the grinder asked for it (only then does it count).
        requested_by_grinder: bool,
        /// It started with an E64 WS's grind, and the knob was not pressed
        /// (yet): the grinder is shown `ON`.
        without_knob: bool,
    },
    Finishing {
        #[serde(skip)]
        until: Instant,
        result: ShotResult,
        aborted: bool,
        /// A result for an E64 WS that none of its polls has shown yet: the
        /// grinder takes it only from a poll that sees it, so the hold lasts
        /// until one does, at most `UNSEEN_HOLD` longer.
        #[serde(skip)]
        unseen: bool,
        /// For the result of a shot without the knob press: when the grinder
        /// forgets its grind, and no longer takes the result.
        #[serde(skip)]
        grind_forgotten_at: Option<Instant>,
    },
}

/// How much longer than `finishing_hold` a result waits for the E64 WS to
/// poll, as after a WiFi drop.
const UNSEEN_HOLD: Duration = Duration::from_secs(60);

/// Things that happened, for a UI or a transcript. `kind` reads
/// `<group>_<object>_<what happened>`, as [`AbortCause`] does: `grinder_*`
/// for what the grinder did, `shot_*` for a shot's course, whoever caused it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MachineEvent {
    /// The grinder finished a grind: an E64 WS posted `/api/v2/brewratio`,
    /// or an E65/E80 sent a brew job (followed by
    /// [`MachineEvent::GrinderShotRequested`]).
    GrinderGrindFinished { result: GrindResult },
    /// The grinder asked for the shot: an E64 WS's knob press (with the
    /// script it runs), or an E65/E80 brew job (with the time it aims for).
    GrinderShotRequested {
        script_id: Option<i64>,
        target_time_ms: Option<u32>,
    },
    /// We entered `ACTIVE SERVING`, or wait for a shot without the knob
    /// press. `human_action` is what to tell the person.
    ShotStarted {
        requested_by_grinder: bool,
        /// It started with an E64 WS's grind. A knob press later in the shot
        /// follows as [`MachineEvent::GrinderShotRequested`].
        without_knob: bool,
        human_action: &'static str,
    },
    /// A shot result was reported and is being shown to the grinder.
    ShotReported {
        result: ShotResult,
        /// Whether the grinder adjusts from its time
        /// (`Machine::grinder_range`); `None` when that is not known.
        in_grinder_range: Option<bool>,
        /// How long the brew ran until the result came, on the machine's
        /// clock (not the shot's own `time_ms`).
        running_ms: u64,
        /// The integration that reported it (its `id`); `None` when it was
        /// typed in the app or sent through the API.
        integration_id: Option<String>,
    },
    /// The shot ended without a result; the grinder skips it. Made with
    /// `MachineEvent::shot_aborted`.
    ShotAborted {
        /// Why, in English words (`AbortCause::text`), as apps from before
        /// `cause` read it.
        reason: &'static str,
        /// Why, as a fixed code for apps to match on.
        cause: AbortCause,
        /// How long the brew ran until it ended, on the machine's clock.
        running_ms: u64,
    },
    /// The shot is over and the machine back to `ON`.
    ShotFinished {
        /// None of the E64 WS's polls saw the result, so it did not get it:
        /// it was off or its WiFi was away for longer than `UNSEEN_HOLD`.
        missed_by_grinder: bool,
    },
}

impl MachineEvent {
    /// The event for a brew that ended for `cause` after running for
    /// `running`, with its words as `reason`.
    pub(crate) fn shot_aborted(cause: AbortCause, running: Duration) -> Self {
        Self::ShotAborted {
            reason: cause.text(),
            cause,
            running_ms: millis(running),
        }
    }
}

/// `d` in whole milliseconds, as the API's `_ms` numbers are.
fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// Why a brew ended without a result, as a fixed code (`cause` next to the
/// English `reason` in the API and the shot history). Apps match on the code,
/// so the words can change without turning a stop made on purpose into an
/// error. Codes read `<group>_<object>_<what happened>`: the group is `shot`
/// or `grinder` (the grinder or the link to it), and the object is left out
/// when the group itself is meant. A shot includes the grinder's request for
/// one (an E65/E80 brew job).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbortCause {
    /// A person aborted it (`POST /api/shot/abort`).
    ShotAbortedByUser,
    /// An E65/E80 grinder asked for a newer shot (a new brew job) before this
    /// one came, or an E64 WS ground again while it waited for a shot without
    /// the knob press: that grind is the shot now.
    GrinderShotReplaced,
    /// The grinder's address changed while it waited for the shot.
    GrinderAddressChanged,
    /// No result came within the shot window.
    ShotTimedOut,
    /// The E65/E80 grinder dropped the shot it asked for (its brew job): it
    /// stopped waiting for it.
    GrinderShotDropped,
    /// The E65/E80 grinder refused to hand the shot it asked for (its brew
    /// job) to this gbs-anywhere.
    GrinderShotRefused,
    /// The E65/E80 grinder no longer knows this gbs-anywhere (its pairing was
    /// cleared there).
    GrinderUnpaired,
    /// Not sent by the machine: the shot history's name for a brew still open
    /// when the grinder asked for the next one (its end was missed).
    ShotEndMissed,
}

impl AbortCause {
    /// Every cause, one entry per variant.
    pub(crate) const ALL: [Self; 8] = [
        Self::ShotAbortedByUser,
        Self::GrinderShotReplaced,
        Self::GrinderAddressChanged,
        Self::ShotTimedOut,
        Self::GrinderShotDropped,
        Self::GrinderShotRefused,
        Self::GrinderUnpaired,
        Self::ShotEndMissed,
    ];

    /// In English words, for logs and the `reason` next to `cause`.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::ShotAbortedByUser => "aborted by user",
            Self::GrinderShotReplaced => "a newer Grind-by-Sync grind replaced it",
            Self::GrinderAddressChanged => "the grinder address changed",
            Self::ShotTimedOut => "no result reported in time",
            Self::GrinderShotDropped => "the grinder stopped waiting before the shot came",
            Self::GrinderShotRefused => "the grinder refused the job",
            Self::GrinderUnpaired => "the grinder no longer knows this gbs-anywhere",
            Self::ShotEndMissed => "the next brew started before this one ended",
        }
    }

    /// Whether someone chose to end the brew, rather than it failing. The
    /// app's `CAUSES` say the same (`onPurpose`), checked in `page.rs`; the
    /// history files it by `ShotOutcome::of`.
    #[cfg(test)]
    pub(crate) fn on_purpose(self) -> bool {
        match self {
            Self::ShotAbortedByUser => true,
            Self::GrinderShotReplaced => true,
            Self::GrinderAddressChanged => true,
            Self::ShotTimedOut => false,
            Self::GrinderShotDropped => false,
            Self::GrinderShotRefused => false,
            Self::GrinderUnpaired => false,
            Self::ShotEndMissed => false,
        }
    }
}

/// A recorded event with a sequence number (monotonic, starts at 1).
#[derive(Debug, Clone, Serialize)]
pub struct EventRecord {
    pub seq: u64,
    #[serde(skip)]
    pub(crate) at: Instant,
    #[serde(flatten)]
    pub event: MachineEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineError {
    /// A result or abort came in while no shot was running.
    NotRunning,
    /// A shot was started while one is running.
    AlreadyRunning,
    /// A result came without a weight, and the grinder sent no recipe weight
    /// to fall back on.
    NoWeight,
}

impl std::fmt::Display for MachineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotRunning => "no shot is running",
            Self::AlreadyRunning => "a shot is already running",
            Self::NoWeight => "no weight given, and the grinder sent no recipe weight",
        })
    }
}

impl MachineError {
    /// As a fixed code, for `code` in the API's errors.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::NotRunning => "shot_not_running",
            Self::AlreadyRunning => "shot_already_running",
            Self::NoWeight => "shot_weight_missing",
        }
    }
}

impl std::error::Error for MachineError {}

const EVENT_CAP: usize = 500;

/// The machine. See the module docs for the state walk.
#[derive(Debug, Clone)]
pub struct Machine {
    config: MachineConfig,
    /// Values served while `Ready` (status, temperatures, tank, script, ...).
    /// Change them to test the grind gate.
    pub(crate) ready: MakoState,
    /// Raw keys merged over every mako reply, for experiments the typed model
    /// cannot express (odd status codes, extra fields). Empty normally.
    pub(crate) overrides: Map<String, Value>,
    phase: Phase,
    /// The brew running (or last run) came from an E65/E80 brew job.
    brew_job: bool,
    /// See [`Machine::grinder_range`].
    range: Option<GrinderRange>,
    last_shot: Option<ShotResult>,
    last_grind: Option<GrindResult>,
    /// When an E64 WS last polled.
    last_poll: Option<Instant>,
    events: VecDeque<EventRecord>,
    seq: u64,
    pub(crate) shot_start_seq: u64,
}

impl Machine {
    pub(crate) fn new(config: MachineConfig) -> Self {
        Self {
            config,
            ready: MakoState::default(),
            overrides: Map::new(),
            phase: Phase::Ready,
            brew_job: false,
            range: None,
            last_shot: None,
            last_grind: None,
            last_poll: None,
            events: VecDeque::new(),
            seq: 0,
            shot_start_seq: 0,
        }
    }

    pub(crate) fn config(&self) -> &MachineConfig {
        &self.config
    }

    /// Changes the shot window: how long a shot waits for its result. A shot
    /// already running keeps its start and ends once the new limit has
    /// passed.
    pub(crate) fn set_shot_window(&mut self, limit: Option<Duration>) {
        self.config.shot_window = limit;
    }

    /// Turns shots without the knob press on or off, from the next grind on.
    pub(crate) fn set_shot_without_knob(&mut self, on: bool) {
        self.config.shot_without_knob = on;
    }

    pub(crate) fn identity(&self) -> &MachineIdentity {
        &self.config.identity
    }

    pub(crate) fn phase(&mut self, now: Instant) -> Phase {
        self.tick(now);
        self.phase
    }

    pub(crate) fn last_shot(&self) -> Option<ShotResult> {
        self.last_shot
    }

    pub(crate) fn last_grind(&self) -> Option<&GrindResult> {
        self.last_grind.as_ref()
    }

    /// The shot times the grinder adjusts from, for its current or last
    /// request: the E64 WS's after a knob press, and within 15 s of the
    /// target time (over 10 s) after an E65/E80 brew job. `None` before the
    /// first request, and after a brew job without a target time.
    pub(crate) fn grinder_range(&self) -> Option<GrinderRange> {
        self.range
    }

    /// The target weight of the last grind's recipe, if the grinder sent one.
    pub(crate) fn recipe_weight_g(&self) -> Option<f64> {
        let g = self.last_grind.as_ref()?.target_weight_g?;
        (g.is_finite() && g > 0.0).then_some(g)
    }

    /// Events with `seq > after`, oldest first (the last few hundred are kept).
    pub(crate) fn events_after(&self, after: u64) -> impl Iterator<Item = &EventRecord> {
        self.events.iter().filter(move |e| e.seq > after)
    }

    pub(crate) fn last_seq(&self) -> u64 {
        self.seq
    }

    /// `POST /api/v2/brewratio` from the grinder. With
    /// [`MachineConfig::shot_without_knob`] it starts the shot. One before it
    /// without the knob press ends, whatever the setting is now: its result
    /// would count for the new grind. With the setting on, so does any result
    /// still shown.
    pub(crate) fn on_grind_result(&mut self, now: Instant, result: GrindResult) {
        self.tick(now);
        match self.phase {
            // Also when the setting was turned off since that shot started.
            Phase::Running {
                since,
                without_knob: true,
                ..
            } => self.abort_shot(now, since, AbortCause::GrinderShotReplaced),
            Phase::Finishing {
                unseen,
                grind_forgotten_at,
                ..
            } if self.config.shot_without_knob || grind_forgotten_at.is_some() => {
                self.finish(now, unseen);
            }
            _ => {}
        }
        self.last_grind = Some(result.clone());
        self.push(now, MachineEvent::GrinderGrindFinished { result });
        if self.config.shot_without_knob && self.phase == Phase::Ready {
            self.range = Some(GrinderRange::E64);
            self.begin(now, true, true);
        }
    }

    /// `POST /api/v2/scripts/execute` from the grinder: the brew starts at
    /// once, since the grinder re-sends the request only a few times before
    /// it gives up on a machine that does not enter `ACTIVE SERVING`.
    /// Repeats while already brewing are those retries and are ignored. A
    /// shot that started without the knob press goes on as the same shot,
    /// timed from the press; once its result is being shown, a late press
    /// does not take it away.
    pub(crate) fn on_start_request(&mut self, now: Instant, script_id: Option<i64>) {
        self.tick(now);
        let pressed_after_all = match self.phase {
            Phase::Running {
                without_knob: false,
                ..
            } => return,
            Phase::Finishing {
                aborted: false,
                grind_forgotten_at: Some(_),
                ..
            } => return,
            Phase::Running { .. } => true,
            _ => false,
        };
        self.range = Some(GrinderRange::E64);
        self.push(
            now,
            MachineEvent::GrinderShotRequested {
                script_id,
                target_time_ms: None,
            },
        );
        if pressed_after_all {
            self.phase = Phase::Running {
                since: now,
                requested_by_grinder: true,
                without_knob: false,
            };
        } else {
            self.begin(now, true, false);
        }
    }

    /// A brew job from an E65/E80 grinder: like a grind result followed by a
    /// knob press, and sent as the same two events. Only taken while
    /// `Ready`; returns whether the shot started.
    pub(crate) fn on_brew_job(
        &mut self,
        now: Instant,
        result: GrindResult,
        target_time_ms: Option<u32>,
    ) -> bool {
        self.tick(now);
        if !matches!(self.phase, Phase::Ready) {
            return false;
        }
        self.last_grind = Some(result.clone());
        self.range = target_time_ms.map(GrinderRange::around);
        self.push(now, MachineEvent::GrinderGrindFinished { result });
        self.push(
            now,
            MachineEvent::GrinderShotRequested {
                script_id: None,
                target_time_ms,
            },
        );
        self.begin(now, true, false);
        self.brew_job = true;
        true
    }

    /// Whether a brew is running for an E65/E80 brew job (not for an E64 WS
    /// knob press or by hand).
    pub(crate) fn brewing_for_brew_job(&mut self, now: Instant) -> bool {
        matches!(self.phase(now), Phase::Running { .. }) && self.brew_job
    }

    /// Start a shot without a grinder request (the grinder will treat it as a
    /// flush; useful to test exactly that).
    pub fn start_shot(&mut self, now: Instant) -> Result<(), MachineError> {
        self.tick(now);
        if matches!(self.phase, Phase::Running { .. }) {
            return Err(MachineError::AlreadyRunning);
        }
        self.begin(now, false, false);
        Ok(())
    }

    /// The human's measured numbers: ends the brew and shows the result. A
    /// weight of 0 (none given) becomes the recipe weight; with no recipe
    /// weight either, the result is refused.
    pub fn report_shot(&mut self, now: Instant, result: ShotResult) -> Result<(), MachineError> {
        self.report_shot_by(now, result, None)
    }

    /// [`Machine::report_shot`] for the integration `integration_id`, which
    /// its event names.
    pub(crate) fn report_shot_by(
        &mut self,
        now: Instant,
        result: ShotResult,
        integration_id: Option<&str>,
    ) -> Result<(), MachineError> {
        self.tick(now);
        let Phase::Running {
            since,
            requested_by_grinder,
            without_knob,
        } = self.phase
        else {
            return Err(MachineError::NotRunning);
        };
        // Never send 0 g: without a weight (or with one no scale shows), use
        // the recipe's.
        let result = if result.weight_g > 0.0 && result.weight_g <= ShotResult::MAX_WEIGHT_G {
            result
        } else {
            ShotResult {
                weight_g: self.recipe_weight_g().ok_or(MachineError::NoWeight)?,

                ..result
            }
        };
        self.phase = Phase::Finishing {
            until: now + self.config.finishing_hold,
            result,
            aborted: false,
            // Only an E64 WS that polls takes its result from a poll; an
            // E65/E80 takes it over the Local WiFi link. It polled around the
            // knob press (or the grind); its WiFi may have been away since.
            unseen: requested_by_grinder
                && !self.brew_job
                && self
                    .last_poll
                    .is_some_and(|p| since.saturating_duration_since(p) < UNSEEN_HOLD),
            grind_forgotten_at: without_knob.then(|| since + E64_KEEPS_GRIND),
        };
        self.last_shot = Some(result);
        self.push(
            now,
            MachineEvent::ShotReported {
                result,
                in_grinder_range: self.range.map(|r| r.contains(result.time_ms)),
                running_ms: millis(now.saturating_duration_since(since)),
                integration_id: integration_id.map(str::to_owned),
            },
        );
        Ok(())
    }

    /// Ends the brew as a user abort (`MA_EXTRACTION_STATUS = 2`): the grinder
    /// skips the result.
    pub fn abort(&mut self, now: Instant) -> Result<(), MachineError> {
        self.give_up(now, AbortCause::ShotAbortedByUser)
    }

    /// Ends the brew for `cause` (say, the grinder stopped waiting for it),
    /// like [`Machine::abort`] but with that cause in the event.
    pub(crate) fn give_up(&mut self, now: Instant, cause: AbortCause) -> Result<(), MachineError> {
        self.tick(now);
        let Phase::Running { since, .. } = self.phase else {
            return Err(MachineError::NotRunning);
        };
        self.abort_shot(now, since, cause);
        Ok(())
    }

    /// Applies time-based transitions. Called by every other method; call it
    /// periodically too if you want events without polls.
    pub(crate) fn tick(&mut self, now: Instant) {
        match self.phase {
            Phase::Running {
                since,
                without_knob,
                ..
            } => {
                let limit = if without_knob {
                    Some(window_without_knob(self.config.shot_window))
                } else {
                    self.config.shot_window
                };
                if let Some(limit) = limit
                    && now.saturating_duration_since(since) >= limit
                {
                    self.abort_shot(now, since, AbortCause::ShotTimedOut);
                }
            }
            Phase::Finishing {
                until,
                unseen,
                grind_forgotten_at,
                ..
            } => {
                let end = if unseen {
                    let held = until + UNSEEN_HOLD;
                    grind_forgotten_at.map_or(held, |t| held.min(t))
                } else {
                    until
                };
                if now >= end {
                    self.finish(now, unseen);
                }
            }
            Phase::Ready => {}
        }
    }

    /// The shot's end: back to `ON`.
    fn finish(&mut self, now: Instant, missed_by_grinder: bool) {
        self.phase = Phase::Ready;
        self.push(now, MachineEvent::ShotFinished { missed_by_grinder });
    }

    /// The typed reply to `GET /api/v2/mako` at `now` (without overrides).
    pub(crate) fn mako(&mut self, now: Instant) -> MakoState {
        self.tick(now);
        let mut s = self.ready.clone();
        match self.phase {
            // Without the knob press, serving would make the shot a flush.
            Phase::Ready
            | Phase::Running {
                without_knob: true, ..
            } => {
                s.extraction_status = EXTRACTION_STATUS_IDLE;
                if let Some(shot) = self.last_shot {
                    s.real_extraction_time_ms = shot.time_ms;
                    s.flow_meter_volume_ml = shot.weight_g;
                }
            }
            Phase::Running { since, .. } => {
                s.status = MachineStatus::ActiveServing;
                s.extraction_status = EXTRACTION_STATUS_BREWING;
                s.real_extraction_time_ms =
                    u32::try_from(now.saturating_duration_since(since).as_millis())
                        .unwrap_or(u32::MAX);
                s.flow_meter_volume_ml = 0.0;
            }
            Phase::Finishing {
                result, aborted, ..
            } => {
                s.status = MachineStatus::ActiveFinishing;
                s.extraction_status = if aborted {
                    EXTRACTION_STATUS_USER_ABORT
                } else {
                    EXTRACTION_STATUS_FINISHED
                };
                s.real_extraction_time_ms = result.time_ms;
                s.flow_meter_volume_ml = result.weight_g;
            }
        }
        s
    }

    /// The reply to the grinder's poll at `now`: [`Machine::mako_json`],
    /// and a result it shows counts as seen.
    pub(crate) fn grinder_poll(&mut self, now: Instant) -> Value {
        let reply = self.mako_json(now);
        self.seen_by_grinder(now);
        reply
    }

    /// [`Machine::grinder_poll`] as the typed reply, for the grinder model.
    #[cfg(test)]
    pub(crate) fn grinder_mako(&mut self, now: Instant) -> MakoState {
        let reply = self.mako(now);
        self.seen_by_grinder(now);
        reply
    }

    fn seen_by_grinder(&mut self, now: Instant) {
        self.last_poll = Some(now);
        if let Phase::Finishing { unseen, .. } = &mut self.phase {
            *unseen = false;
        }
    }

    /// The JSON body for `GET /api/v2/mako` at `now`, overrides applied.
    pub(crate) fn mako_json(&mut self, now: Instant) -> Value {
        let mut v = serde_json::to_value(self.mako(now)).unwrap_or(Value::Null);
        if let Value::Object(obj) = &mut v {
            for (k, val) in &self.overrides {
                obj.insert(k.clone(), val.clone());
            }
        }
        v
    }

    fn begin(&mut self, now: Instant, requested_by_grinder: bool, without_knob: bool) {
        self.phase = Phase::Running {
            since: now,
            requested_by_grinder,
            without_knob,
        };
        self.brew_job = false;
        let human_action = if without_knob {
            "Start the shot on the machine now (no knob press needed), then report time and weight."
        } else if requested_by_grinder {
            "Start the shot on the machine now, then report time and weight."
        } else {
            "Brew started without a grinder request: the grinder will count it as a flush."
        };
        self.push(
            now,
            MachineEvent::ShotStarted {
                requested_by_grinder,
                without_knob,
                human_action,
            },
        );
        self.shot_start_seq = self.seq;
    }

    fn abort_shot(&mut self, now: Instant, since: Instant, cause: AbortCause) {
        let running = now.saturating_duration_since(since);
        // An E64 WS whose knob was not pressed knows of no shot to skip.
        let unknown = matches!(
            self.phase,
            Phase::Running {
                without_knob: true,
                ..
            }
        );
        // The hold is for the E64 WS's polls. The newer grind of an E65/E80
        // is already waiting for its shot.
        let hold = if unknown || cause == AbortCause::GrinderShotReplaced {
            Duration::ZERO
        } else {
            self.config.finishing_hold
        };
        self.phase = Phase::Finishing {
            until: now + hold,
            result: ShotResult::new(running, 0.0),
            aborted: true,
            unseen: false,
            grind_forgotten_at: None,
        };
        self.push(now, MachineEvent::shot_aborted(cause, running));
        if unknown {
            // At once, or the poll that finds the time is up would show it.
            self.finish(now, false);
        }
    }

    fn push(&mut self, at: Instant, event: MachineEvent) {
        self.seq += 1;
        if self.events.len() == EVENT_CAP {
            self.events.pop_front();
        }
        self.events.push_back(EventRecord {
            seq: self.seq,
            at,
            event,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{BrewState, GrinderEvent, GrinderModel};

    const POLL: Duration = Duration::from_secs(2);

    /// Whether the last shot that finished by `t` was missed by the grinder.
    fn missed(m: &mut Machine, t: Instant) -> Option<bool> {
        m.tick(t);
        m.events_after(0)
            .filter_map(|e| match e.event {
                MachineEvent::ShotFinished { missed_by_grinder } => Some(missed_by_grinder),
                _ => None,
            })
            .last()
    }

    /// Polls the machine every 2 s through the grinder model, like the real
    /// grinder, and returns the accepted shot time if any.
    fn poll_until_ready(m: &mut Machine, g: &mut GrinderModel, mut t: Instant) -> Option<u32> {
        let mut accepted = None;
        for _ in 0..20 {
            for e in g.observe(&m.grinder_mako(t)) {
                if let GrinderEvent::ShotAccepted { time_ms, .. } = e {
                    accepted = Some(time_ms);
                }
            }
            if matches!(m.phase(t), Phase::Ready) {
                break;
            }
            t += POLL;
        }
        accepted
    }

    #[test]
    fn typed_shot_time_stays_in_range() {
        let secs = ShotResult::time_from_secs;
        assert_eq!(secs(28.5), Some(Duration::from_millis(28_500)));
        assert_eq!(secs(0.0), Some(Duration::ZERO));
        assert_eq!(secs(600.0), Some(ShotResult::MAX_TIME));
        for bad in [-1.0, 600.1, 1e20, f64::INFINITY, f64::NAN] {
            assert_eq!(secs(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_e64_adjusts_from_shots_over_10_s_up_to_80_s() {
        for (ms, expected) in [
            (0, false),
            (10_000, false),
            (10_001, true),
            (28_500, true),
            (80_000, true),
            (80_001, false),
        ] {
            assert_eq!(GrinderRange::E64.contains(ms), expected, "{ms} ms");
        }
    }

    #[test]
    fn an_e65_adjusts_from_shots_within_15_s_of_the_target_over_10_s() {
        let window = |target_ms| {
            let r = GrinderRange::around(target_ms);
            (r.min_ms, r.max_ms)
        };
        assert_eq!(window(28_000), (13_000, 43_000));
        // Never down to 10 s, however short the target.
        assert_eq!(window(20_000), (10_000, 35_000));
        assert_eq!(window(12_000), (10_000, 27_000));
        assert_eq!(window(5_000), (10_000, 20_000));
        // Nor over the longest time the grinder can take, however long.
        assert_eq!(window(60_000), (45_000, 65_535));
        assert_eq!(window(u32::MAX), (65_535, 65_535));
        for (target_ms, ms, expected) in [
            (28_000, 13_000, false),
            (28_000, 43_000, true),
            (24_000, 11_000, true),
            (20_000, 10_000, false),
            (20_000, 10_001, true),
            (60_000, 65_535, true),
            (60_000, 65_536, false),
        ] {
            let adjusts = GrinderRange::around(target_ms).contains(ms);
            assert_eq!(adjusts, expected, "{ms} ms for {target_ms} ms");
        }
    }

    /// Reports a shot of `ms` and returns its `in_grinder_range`; `t` moves
    /// on past the time the shot is shown.
    fn reported(m: &mut Machine, t: &mut Instant, ms: u64) -> Option<bool> {
        m.report_shot(*t, ShotResult::new(Duration::from_millis(ms), 40.0))
            .unwrap();
        *t += Duration::from_secs(10);
        match m.events_after(0).last().map(|e| &e.event) {
            Some(MachineEvent::ShotReported {
                in_grinder_range, ..
            }) => *in_grinder_range,
            other => panic!("not a shot: {other:?}"),
        }
    }

    #[test]
    fn each_shot_is_checked_against_the_window_of_its_request() {
        let mut t = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        assert_eq!(m.grinder_range(), None, "no request yet");
        let job = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":40}"#).unwrap();

        assert!(m.on_brew_job(t, job.clone(), Some(28_000)));
        assert_eq!(m.grinder_range(), Some(GrinderRange::around(28_000)));
        assert_eq!(reported(&mut m, &mut t, 12_000), Some(false));
        assert!(m.on_brew_job(t, job.clone(), Some(24_000)));
        // A knob press while that brew runs is ignored, its window too.
        m.on_start_request(t, Some(9));
        assert_eq!(m.grinder_range(), Some(GrinderRange::around(24_000)));
        assert_eq!(reported(&mut m, &mut t, 11_000), Some(true));

        // Without a target time, the window is not known.
        assert!(m.on_brew_job(t, job.clone(), None));
        assert_eq!(m.grinder_range(), None);
        assert_eq!(reported(&mut m, &mut t, 50_000), None);

        m.on_start_request(t, Some(9));
        assert_eq!(m.grinder_range(), Some(GrinderRange::E64), "a knob press");
        // A brew job while that brew runs is refused and leaves its window.
        assert!(!m.on_brew_job(t, job.clone(), Some(40_000)));
        assert_eq!(m.grinder_range(), Some(GrinderRange::E64));
        assert_eq!(reported(&mut m, &mut t, 50_000), Some(true));
        // A flush started by hand keeps the window of the last request.
        m.start_shot(t).unwrap();
        assert_eq!(m.grinder_range(), Some(GrinderRange::E64));
    }

    #[test]
    fn human_shot_is_accepted_by_the_grinder_model() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        let mut g = GrinderModel::default();
        g.observe(&m.grinder_mako(t0));

        g.request_start();
        m.on_start_request(t0, Some(9));
        let t1 = t0 + POLL;
        g.observe(&m.grinder_mako(t1));
        assert_eq!(g.brew_state(), BrewState::Extraction);
        assert_eq!(m.mako(t1).real_extraction_time_ms, 2000);

        // The grinder retries while we brew: ignored.
        m.on_start_request(t1, Some(9));

        let t2 = t1 + Duration::from_secs(28);
        g.observe(&m.grinder_mako(t2));
        m.report_shot(t2, ShotResult::new(Duration::from_secs(30), 36.0))
            .unwrap();
        // How long the brew ran, from the request: on the machine's clock.
        assert!(matches!(
            m.events_after(0).last().map(|e| &e.event),
            Some(MachineEvent::ShotReported {
                running_ms: 30_000,
                ..
            })
        ));
        assert_eq!(poll_until_ready(&mut m, &mut g, t2), Some(30_000));
        assert_eq!(
            m.mako(t2 + Duration::from_secs(60)).status,
            MachineStatus::On
        );
    }

    /// Runs a shot the grinder asked for, reports it, and polls like the
    /// grinder: the first poll `phase` before the report, then `gaps` apart
    /// (in turn, from the `first` one). Says whether the grinder took it.
    fn taken(hold: Duration, phase: Duration, gaps: &[Duration], first: usize) -> bool {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig {
            finishing_hold: hold,
            ..MachineConfig::default()
        });
        let mut g = GrinderModel::default();
        g.observe(&m.grinder_mako(t0));
        g.request_start();
        m.on_start_request(t0, Some(9));
        g.observe(&m.grinder_mako(t0 + POLL));
        let reported = t0 + Duration::from_secs(30);
        let mut t = reported - phase;
        g.observe(&m.grinder_mako(t));
        m.report_shot(reported, ShotResult::new(Duration::from_secs(28), 36.0))
            .unwrap();
        for gap in gaps.iter().cycle().skip(first).take(20) {
            t += *gap;
            let accepted = g
                .observe(&m.grinder_mako(t))
                .iter()
                .any(|e| matches!(e, GrinderEvent::ShotAccepted { .. }));
            if accepted {
                return true;
            }
        }
        false
    }

    #[test]
    fn a_shot_held_for_the_shortest_hold_is_always_taken() {
        // About every 2 s, some polls late.
        let gaps = [2000, 2400, 1600, 2900, 2000].map(Duration::from_millis);
        let mut missed = 0;
        for first in 0..gaps.len() {
            for tenths in 0..20 {
                let phase = Duration::from_millis(tenths * 100);
                assert!(
                    taken(crate::protocol::MIN_FINISHING_HOLD, phase, &gaps, first),
                    "phase {phase:?}, from gap {first}"
                );
                if !taken(Duration::from_secs(1), phase, &gaps, first) {
                    missed += 1;
                }
            }
        }
        // Held until a poll has seen it, also when the hold is shorter.
        assert_eq!(missed, 0);
    }

    #[test]
    fn a_newer_brew_job_does_not_wait_for_the_hold() {
        let t = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        let grind = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":36}"#).unwrap();
        assert!(m.on_brew_job(t, grind.clone(), None));
        m.give_up(t, AbortCause::GrinderShotReplaced).unwrap();
        assert!(m.on_brew_job(t, grind.clone(), None), "at once");
        // Any other end is shown for the hold.
        m.abort(t).unwrap();
        assert!(!m.on_brew_job(t, grind, None));
    }

    #[test]
    fn a_result_waits_for_a_poll_that_sees_it() {
        let mut t = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        let mut g = GrinderModel::default();
        g.observe(&m.grinder_mako(t));
        g.request_start();
        m.on_start_request(t, Some(9));
        t += POLL;
        g.observe(&m.grinder_mako(t));
        t += Duration::from_secs(25);
        m.report_shot(t, ShotResult::new(Duration::from_secs(25), 36.0))
            .unwrap();
        // The grinder's WiFi drops for 20 s, well past the 6 s hold; the
        // page's own look at the state does not count.
        let _ = m.mako(t + Duration::from_secs(10));
        t += Duration::from_secs(20);
        assert!(matches!(m.phase(t), Phase::Finishing { .. }));
        assert_eq!(poll_until_ready(&mut m, &mut g, t), Some(25_000));
        assert!(matches!(m.phase(t + POLL), Phase::Ready));

        // Its WiFi goes right after the knob press and is back 8 s after the
        // result, over a minute later.
        let _ = m.grinder_mako(t);
        g.request_start();
        m.on_start_request(t, Some(9));
        g.observe(&m.grinder_mako(t));
        t += Duration::from_secs(63);
        m.report_shot(t, ShotResult::new(Duration::from_secs(30), 36.0))
            .unwrap();
        t += Duration::from_secs(8);
        assert_eq!(poll_until_ready(&mut m, &mut g, t), Some(30_000));
        assert_eq!(missed(&mut m, t + POLL), Some(false));
        t += POLL;

        // A grinder that never comes back: ready a minute after the hold.
        let _ = m.grinder_mako(t);
        m.on_start_request(t, Some(9));
        m.report_shot(t, ShotResult::new(Duration::from_secs(25), 36.0))
            .unwrap();
        let hold = m.config().finishing_hold;
        assert!(matches!(
            m.phase(t + hold + Duration::from_secs(59)),
            Phase::Finishing { .. }
        ));
        assert!(matches!(m.phase(t + hold + UNSEEN_HOLD), Phase::Ready));
        assert_eq!(missed(&mut m, t + hold + UNSEEN_HOLD), Some(true));

        // Started by hand, or aborted: the hold as set.
        let t = t + Duration::from_secs(600);
        let _ = m.grinder_mako(t);
        m.start_shot(t).unwrap();
        m.report_shot(t, ShotResult::new(Duration::from_secs(25), 36.0))
            .unwrap();
        assert!(matches!(m.phase(t + hold), Phase::Ready));
        m.on_start_request(t + hold, Some(9));
        m.abort(t + hold).unwrap();
        assert!(matches!(m.phase(t + hold + hold), Phase::Ready));

        // No E64 WS polling (an E65/E80 set up, a request sent by hand):
        // the hold as set.
        let t = t + Duration::from_secs(600);
        m.on_start_request(t, Some(9));
        m.report_shot(t, ShotResult::new(Duration::from_secs(25), 36.0))
            .unwrap();
        assert!(matches!(m.phase(t + hold), Phase::Ready));
    }

    #[test]
    fn shot_without_weight_gets_the_recipe_weight_never_zero() {
        let t0 = Instant::now();
        let time = Duration::from_secs(30);
        let mut m = Machine::new(MachineConfig::default());
        m.on_start_request(t0, Some(9));
        assert_eq!(
            m.report_shot(t0, ShotResult::new(time, 0.0)),
            Err(MachineError::NoWeight),
            "no recipe weight to fall back on"
        );
        assert!(
            matches!(m.phase(t0), Phase::Running { .. }),
            "still brewing"
        );

        let recipe = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":36.5}"#).unwrap();
        m.on_grind_result(t0, recipe);
        for none in [0.0, -1.0, f64::NAN, 5000.1, 1e300, f64::INFINITY] {
            let mut m = m.clone();
            m.report_shot(t0, ShotResult::new(time, none)).unwrap();
            assert_eq!(m.last_shot().unwrap().weight_g, 36.5, "{none}");
        }
        m.report_shot(t0, ShotResult::new(time, 38.0)).unwrap();
        assert_eq!(m.last_shot().unwrap().weight_g, 38.0, "a weight is kept");
    }

    #[test]
    fn manual_start_counts_as_flush() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        let mut g = GrinderModel::default();
        g.observe(&m.grinder_mako(t0));
        m.start_shot(t0).unwrap();
        g.observe(&m.grinder_mako(t0 + POLL));
        assert_eq!(g.brew_state(), BrewState::Flushing);
        m.report_shot(t0 + POLL, ShotResult::new(Duration::from_secs(25), 30.0))
            .unwrap();
        assert_eq!(poll_until_ready(&mut m, &mut g, t0 + POLL), None);
    }

    #[test]
    fn abort_and_timeout() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        assert_eq!(m.abort(t0), Err(MachineError::NotRunning));
        m.on_start_request(t0, Some(9));
        m.abort(t0 + POLL).unwrap();
        assert_eq!(
            m.mako(t0 + POLL).extraction_status,
            EXTRACTION_STATUS_USER_ABORT
        );

        let mut m = Machine::new(MachineConfig::default());
        m.on_start_request(t0, Some(9));
        let late = t0 + Duration::from_secs(181);
        assert!(matches!(
            m.phase(late),
            Phase::Finishing { aborted: true, .. }
        ));
        assert!(m.events_after(0).any(|e| e.event
            == MachineEvent::ShotAborted {
                reason: "no result reported in time",
                cause: AbortCause::ShotTimedOut,
                running_ms: 181_000,
            }));
    }

    #[test]
    fn an_abort_says_why_in_words_and_as_a_code() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        m.on_start_request(t0, Some(9));
        m.abort(t0 + POLL).unwrap();
        let aborted = m.events_after(0).last().unwrap();
        assert_eq!(
            serde_json::to_value(aborted).unwrap(),
            serde_json::json!({
                "seq": 3,
                "kind": "shot_aborted",
                "reason": "aborted by user",
                "cause": "shot_aborted_by_user",
                "running_ms": 2_000,
            })
        );
        // Each cause has its own words: the history finds the cause of a shot
        // saved before `cause` by them.
        let texts: std::collections::BTreeSet<_> =
            AbortCause::ALL.iter().map(|c| c.text()).collect();
        assert_eq!(texts.len(), AbortCause::ALL.len());
    }

    #[test]
    fn every_cause_is_in_all() {
        use AbortCause::*;
        let every = [
            ShotAbortedByUser,
            GrinderShotReplaced,
            GrinderAddressChanged,
            ShotTimedOut,
            GrinderShotDropped,
            GrinderShotRefused,
            GrinderUnpaired,
            ShotEndMissed,
        ];
        for cause in every {
            // No wildcard: a new cause stops this from compiling. Add it here,
            // to `every` above and to `AbortCause::ALL`.
            match cause {
                ShotAbortedByUser
                | GrinderShotReplaced
                | GrinderAddressChanged
                | ShotTimedOut
                | GrinderShotDropped
                | GrinderShotRefused
                | GrinderUnpaired
                | ShotEndMissed => {}
            }
        }
        assert_eq!(AbortCause::ALL, every);
    }

    #[test]
    fn a_brew_job_starts_a_grinder_brew_only_when_ready() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        let job = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":40}"#).unwrap();
        assert!(m.on_brew_job(t0, job.clone(), Some(28_000)));
        assert!(matches!(
            m.phase(t0),
            Phase::Running {
                requested_by_grinder: true,
                ..
            }
        ));
        assert_eq!(m.recipe_weight_g(), Some(40.0));
        assert!(m.brewing_for_brew_job(t0));
        assert!(!m.on_brew_job(t0, job, None), "one brew at a time");
        m.give_up(t0, AbortCause::GrinderShotDropped).unwrap();
        assert!(!m.brewing_for_brew_job(t0), "over");
        let mut knob = Machine::new(MachineConfig::default());
        knob.on_start_request(t0, Some(9));
        assert!(!knob.brewing_for_brew_job(t0), "an E64 WS knob press");
        assert!(m.events_after(0).any(|e| matches!(
            e.event,
            MachineEvent::ShotAborted {
                cause: AbortCause::GrinderShotDropped,
                ..
            }
        )));
    }

    #[test]
    fn a_new_shot_window_counts_for_the_running_shot() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        m.on_start_request(t0, Some(9));
        m.set_shot_window(Some(Duration::from_secs(90)));
        assert!(matches!(
            m.phase(t0 + Duration::from_secs(89)),
            Phase::Running { .. }
        ));
        assert!(matches!(
            m.phase(t0 + Duration::from_secs(90)),
            Phase::Finishing { aborted: true, .. }
        ));

        let mut m = Machine::new(MachineConfig::default());
        m.set_shot_window(None);
        m.on_start_request(t0, Some(9));
        let much_later = t0 + Duration::from_secs(4 * 3600);
        assert!(matches!(m.phase(much_later), Phase::Running { .. }));
    }

    #[test]
    fn the_config_shows_as_it_always_did() {
        let config = MachineConfig {
            finishing_hold: Duration::from_millis(6500),
            ..MachineConfig::default()
        };
        let mut shown = serde_json::to_value(&config).unwrap();
        assert_eq!(shown["identity"]["MA_SN"], "0000000000");
        shown.as_object_mut().unwrap().remove("identity");
        assert_eq!(
            shown,
            serde_json::json!({
                "finishing_hold_s": 6.5,
                "shot_window_s": 180,
                "shot_without_knob": false,
                "serve_on_start_request": true,
                "extraction_status_idle": 0,
                "extraction_status_brewing": 1,
                "extraction_status_finished": 1,
            })
        );
        let unlimited = MachineConfig {
            shot_window: None,
            ..config
        };
        assert_eq!(
            serde_json::to_value(&unlimited).unwrap()["shot_window_s"],
            0
        );
    }

    #[test]
    fn overrides_win() {
        let t0 = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        m.overrides.insert("MA_STATUS".into(), Value::from(7));
        assert_eq!(m.mako_json(t0)["MA_STATUS"], 7);
    }

    /// A machine set to shots without the knob press, and a grinder that
    /// has just polled it.
    fn without_knob(t: Instant) -> (Machine, GrinderModel) {
        let mut m = Machine::new(MachineConfig {
            shot_without_knob: true,
            ..MachineConfig::default()
        });
        let mut g = GrinderModel::default();
        g.observe(&m.grinder_mako(t));
        (m, g)
    }

    fn grind(m: &mut Machine, t: Instant) {
        let result = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":36}"#).unwrap();
        m.on_grind_result(t, result);
    }

    /// Polls like the grinder from `from` up to `to`; the shots it accepts.
    fn polled(m: &mut Machine, g: &mut GrinderModel, from: Instant, to: Instant) -> Vec<u32> {
        let mut accepted = Vec::new();
        let mut t = from;
        while t < to {
            for e in g.observe(&m.grinder_mako(t)) {
                if let GrinderEvent::ShotAccepted { time_ms, .. } = e {
                    accepted.push(time_ms);
                }
            }
            assert_ne!(g.brew_state(), BrewState::Aborted, "an abort was shown");
            t += POLL;
        }
        accepted
    }

    /// What happened, by the events' `kind`, and the `cause` of an abort.
    fn course(m: &Machine) -> Vec<String> {
        m.events_after(0)
            .map(|e| {
                let v = serde_json::to_value(&e.event).unwrap();
                v["cause"].as_str().or(v["kind"].as_str()).unwrap().into()
            })
            .collect()
    }

    const S: Duration = Duration::from_secs(1);

    fn shot(secs: u64) -> ShotResult {
        ShotResult::new(S * u32::try_from(secs).unwrap(), 36.0)
    }

    #[test]
    fn a_grind_alone_starts_no_shot_unless_set() {
        let t = Instant::now();
        let mut m = Machine::new(MachineConfig::default());
        grind(&mut m, t);
        assert_eq!(m.phase(t), Phase::Ready);
        assert_eq!(m.report_shot(t, shot(28)), Err(MachineError::NotRunning));
    }

    #[test]
    fn a_shot_without_the_knob_press_is_accepted_again_and_again() {
        let mut t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        for secs in [28, 31, 25] {
            grind(&mut m, t);
            assert_eq!(m.grinder_range(), Some(GrinderRange::E64));
            // The grinder sees an idle machine, which also lets it grind.
            assert!(polled(&mut m, &mut g, t, t + S * 40).is_empty());
            assert_eq!(g.brew_state(), BrewState::Idle);
            assert_eq!(m.mako(t).status, MachineStatus::On);
            assert!(m.mako(t).grind_blocked().is_none());
            t += S * 40;
            m.report_shot(t, shot(secs)).unwrap();
            let end = t + S * 20;
            let expected = u32::try_from(secs).unwrap() * 1000;
            assert_eq!(polled(&mut m, &mut g, t, end), [expected]);
            assert_eq!(missed(&mut m, end), Some(false));
            t = end;
        }
    }

    #[test]
    fn a_knob_press_after_all_goes_on_with_the_same_shot() {
        let t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        grind(&mut m, t);
        let id = m.shot_start_seq;
        polled(&mut m, &mut g, t, t + S * 170);
        // Pressed just before the 3 minutes since the grind are over: the
        // shot window starts over.
        let pressed = t + S * 170;
        g.request_start();
        m.on_start_request(pressed, Some(9));
        m.on_start_request(pressed + S, Some(9)); // the grinder's retry
        assert_eq!(m.mako(pressed + S).status, MachineStatus::ActiveServing);
        assert_eq!(m.mako(pressed + S).real_extraction_time_ms, 1000);
        polled(&mut m, &mut g, pressed + S, pressed + S * 30);
        assert_eq!(g.brew_state(), BrewState::Extraction);
        assert_eq!(m.shot_start_seq, id);
        let end = pressed + S * 30;
        m.report_shot(end, shot(28)).unwrap();
        assert_eq!(polled(&mut m, &mut g, end, end + S * 10), [28_000]);
        assert_eq!(
            course(&m),
            [
                "grinder_grind_finished",
                "shot_started",
                "grinder_shot_requested",
                "shot_reported",
                "shot_finished"
            ]
        );
    }

    #[test]
    fn a_late_knob_press_does_not_take_the_result_away() {
        let t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        grind(&mut m, t);
        polled(&mut m, &mut g, t, t + S * 30);
        let end = t + S * 30;
        m.report_shot(end, shot(28)).unwrap();
        g.request_start();
        m.on_start_request(end + S, Some(9));
        assert_eq!(polled(&mut m, &mut g, end + S, end + S * 20), [28_000]);
        assert_eq!(m.phase(end + S * 20), Phase::Ready);
        // Once it is over, a press asks for a shot as ever.
        m.on_start_request(end + S * 20, Some(9));
        assert_eq!(
            m.mako(end + S * 20).status,
            MachineStatus::ActiveServing,
            "the next shot"
        );
    }

    #[test]
    fn a_shot_without_the_knob_press_ends_quietly() {
        for (window, ends) in [
            (Some(S * 180), S * 180),
            (Some(S * 600), MAX_WITHOUT_KNOB),
            (None, MAX_WITHOUT_KNOB),
        ] {
            let t = Instant::now();
            let (mut m, mut g) = without_knob(t);
            m.set_shot_window(window);
            grind(&mut m, t);
            assert!(matches!(m.phase(t + ends - S), Phase::Running { .. }));
            // Never shown as an aborted brew: the grinder knows of none.
            assert!(polled(&mut m, &mut g, t, t + ends + S * 10).is_empty());
            assert_eq!(g.brew_state(), BrewState::Idle);
            assert_eq!(m.phase(t + ends), Phase::Ready, "{window:?}");
            assert_eq!(course(&m)[2..], ["shot_timed_out", "shot_finished"]);
        }

        let t = Instant::now();
        let (mut m, _) = without_knob(t);
        grind(&mut m, t);
        m.abort(t + S).unwrap();
        assert_eq!(m.mako(t + S).status, MachineStatus::On);
        assert_eq!(course(&m)[2..], ["shot_aborted_by_user", "shot_finished"]);
    }

    #[test]
    fn a_newer_grind_is_the_shot_now() {
        let t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        grind(&mut m, t);
        grind(&mut m, t + S * 20);
        assert_eq!(
            course(&m),
            [
                "grinder_grind_finished",
                "shot_started",
                "grinder_shot_replaced",
                "shot_finished",
                "grinder_grind_finished",
                "shot_started"
            ]
        );
        // A result still shown would count for the newer grind: it goes.
        let end = t + S * 50;
        polled(&mut m, &mut g, t + S * 20, end);
        m.report_shot(end, shot(28)).unwrap();
        grind(&mut m, end + S);
        assert_eq!(missed(&mut m, end + S), Some(true));
        assert!(polled(&mut m, &mut g, end + S, end + S * 20).is_empty());
        m.report_shot(end + S * 20, shot(30)).unwrap();
        assert_eq!(polled(&mut m, &mut g, end + S * 20, end + S * 30), [30_000]);

        // A shot the knob started goes on, as without the setting.
        let t = end + S * 60;
        m.on_start_request(t, Some(9));
        let id = m.shot_start_seq;
        grind(&mut m, t + S);
        assert_eq!(m.shot_start_seq, id);
        assert_eq!(m.mako(t + S).status, MachineStatus::ActiveServing);
    }

    #[test]
    fn a_result_is_not_shown_after_the_grinder_forgot_the_grind() {
        let t = Instant::now();
        let (mut m, _) = without_knob(t);
        m.set_shot_window(None);
        grind(&mut m, t);
        // Its WiFi is away: the result waits, but not past the 5 minutes.
        let end = t + S * 280;
        m.report_shot(end, shot(28)).unwrap();
        assert_eq!(m.mako(t + S * 299).status, MachineStatus::ActiveFinishing);
        assert_eq!(m.mako(t + S * 300).status, MachineStatus::On);
        assert_eq!(missed(&mut m, t + S * 300), Some(true));
    }

    #[test]
    fn turning_it_off_keeps_the_shot_that_waits() {
        let t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        grind(&mut m, t);
        m.set_shot_without_knob(false);
        polled(&mut m, &mut g, t, t + S * 30);
        m.report_shot(t + S * 30, shot(28)).unwrap();
        assert_eq!(polled(&mut m, &mut g, t + S * 30, t + S * 40), [28_000]);
        grind(&mut m, t + S * 60);
        assert_eq!(m.phase(t + S * 60), Phase::Ready, "the next one needs it");

        // A newer grind ends a shot that still waits, and a result still
        // shown: neither is for that grind.
        for reported in [false, true] {
            let (mut m, _) = without_knob(t);
            grind(&mut m, t);
            m.set_shot_without_knob(false);
            if reported {
                m.report_shot(t + S * 30, shot(28)).unwrap();
            }
            grind(&mut m, t + S * 31);
            assert_eq!(m.phase(t + S * 31), Phase::Ready, "{reported}");
        }
    }

    #[test]
    fn after_a_flush_a_shot_needs_one_knob_press() {
        let t = Instant::now();
        let (mut m, mut g) = without_knob(t);
        m.start_shot(t).unwrap();
        polled(&mut m, &mut g, t, t + S * 10);
        m.report_shot(t + S * 10, shot(5)).unwrap();
        assert!(polled(&mut m, &mut g, t + S * 10, t + S * 30).is_empty());
        let t = t + S * 30;
        grind(&mut m, t);
        m.report_shot(t + S * 30, shot(28)).unwrap();
        assert!(polled(&mut m, &mut g, t + S * 30, t + S * 50).is_empty());
        let t = t + S * 50;
        grind(&mut m, t);
        g.request_start();
        m.on_start_request(t + S * 5, Some(9));
        polled(&mut m, &mut g, t + S * 5, t + S * 35);
        m.report_shot(t + S * 35, shot(28)).unwrap();
        assert_eq!(polled(&mut m, &mut g, t + S * 35, t + S * 50), [28_000]);
        // And none from then on.
        let t = t + S * 50;
        grind(&mut m, t);
        polled(&mut m, &mut g, t, t + S * 30);
        m.report_shot(t + S * 30, shot(30)).unwrap();
        assert_eq!(polled(&mut m, &mut g, t + S * 30, t + S * 40), [30_000]);
    }

    #[test]
    fn a_brew_job_does_not_depend_on_the_setting() {
        let t = Instant::now();
        let (mut m, _) = without_knob(t);
        let result = GrindResult::parse(br#"{"SYNC_BEVERAGE_WEIGHT":36}"#).unwrap();
        assert!(m.on_brew_job(t, result, Some(28_000)));
        assert!(matches!(
            m.phase(t),
            Phase::Running {
                without_knob: false,
                ..
            }
        ));
        assert_eq!(m.mako(t).status, MachineStatus::ActiveServing);
    }
}
