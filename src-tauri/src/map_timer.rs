//! Map timer and map statistics: how long each map took, read from the game's
//! log file ([`crate::client_log`]). Off until the player turns it on.
//!
//! It only shows information. Nothing here may ever act on the game: GGG
//! allows reading the log when the player knows about it, and forbids any
//! action that reacts to it.
//!
//! The finished maps are kept in `<data_dir>/map-history.json`, on this PC
//! only: area, times, deaths and levels, never a character name.

use crate::client_log::{self, LogEvent, LogLine, LogTail};
use crate::game_window::GameTracker;
use crate::logger::Logger;
use crate::server::ServerHandle;
use crate::types::{Game, IpcEvent, Target};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const EV_STATE: &str = "MAIN->CLIENT::map-timer";
pub const EV_RUNS: &str = "MAIN->CLIENT::map-runs";

const HISTORY_FILE: &str = "map-history.json";
const MAX_RUNS: usize = 10_000;
/// How often the log is read while the game runs. The times come from the log,
/// so only the start of a new map is shown this much later.
const POLL: Duration = Duration::from_secs(1);
/// How often the game and its log file are looked for.
const LOOK_FOR_GAME: Duration = Duration::from_secs(5);
/// New maps are written to the history file this much later, all at once. What
/// is lost when the app ends before is read from the log again.
const SAVE_DELAY: Duration = Duration::from_secs(120);
/// How long quitting waits for the last maps to be written.
const QUIT_WAIT: Duration = Duration::from_secs(2);
/// How much of the log is read at the start, to catch up on the maps played
/// since the app last ran and to know the current one.
const CATCH_UP: u64 = 16 * 1024 * 1024;

/// One map (also a boss fight, a logbook, a trial, ...), from the first time it
/// was entered to the last time it was left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    /// Local time in ms (see [`LogLine::at`]); also what identifies a run.
    pub start: i64,
    pub end: i64,
    /// The game's id of the area ("MapFlotsam").
    pub id: String,
    /// In the language of the game; empty for a labyrinth, whose rooms all
    /// have names of their own.
    pub name: String,
    pub level: u32,
    /// Time in the map, in hideouts and towns until the next map, and AFK.
    pub ms: u64,
    pub rest: u64,
    pub afk: u64,
    pub deaths: u32,
    /// Level ups during the run and the last level reached.
    pub ups: u32,
    pub reached: u32,
}

const LABYRINTH: &str = "Labyrinth";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The game was just started.
    Out,
    Run,
    /// Hideouts, towns and the like.
    Rest,
    /// The campaign.
    Other,
}

/// Areas without enemies that neither look like a town nor like a hideout.
const PEACEFUL: [&str; 6] = [
    "ChayulaLeague",
    "KalguuranSettlersLeague",
    "SanctumFoyer_Fellshrine",
    "G2_13",
    "Map_HildaCampsite",
    "MapUniqueMerchant03_Raft",
];

/// New leagues bring new areas, so whatever is not known to be something else
/// counts as a map.
fn place_of(id: &str, level: u32) -> Place {
    let town = id.len() >= 5
        && id
            .get(id.len() - 5..)
            .is_some_and(|end| end.eq_ignore_ascii_case("_town"));
    let map = id.starts_with("Map");
    if PEACEFUL.contains(&id)
        || town
        || id.ends_with("_Airlock")
        || (id.contains("Hideout") && !map)
        // Maven's is where her invitations are fought
        || (id.contains("Hub") && id != "MavenHub")
    {
        Place::Rest
    } else if map || (level >= 65 && !is_campaign(id)) || level >= 68 {
        Place::Run
    } else {
        Place::Other
    }
}

/// `1_1_2` (PoE 1), `G1_2` and `P1_2` (PoE 2).
fn is_campaign(id: &str) -> bool {
    let id = id.strip_prefix(['G', 'P', 'C']).unwrap_or(id);
    let digits = id.len() - id.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    digits > 0 && id[digits..].starts_with('_') && !id.contains(LABYRINTH)
}

struct OpenRun {
    run: Run,
    /// The map and the side areas entered from it, as (id, seed).
    areas: Vec<(String, u32)>,
}

/// Turns the lines of the log into runs.
struct Tracker {
    place: Place,
    /// See [`LogEvent::NoArea`].
    away: bool,
    afk: bool,
    /// Uptime of the last line; time is counted up to it.
    last: Option<u32>,
    /// The current run and those before it, which can still be entered again.
    open: VecDeque<OpenRun>,
    /// Start of the first run: the log may have been read from its middle on.
    first: Option<i64>,
    changed: Vec<Run>,
}

const OPEN_RUNS: usize = 4;

impl Tracker {
    fn new() -> Self {
        Self {
            place: Place::Out,
            away: false,
            afk: false,
            last: None,
            open: VecDeque::new(),
            first: None,
            changed: Vec::new(),
        }
    }

    fn on_line(&mut self, line: LogLine) {
        if let Some(tick) = line.tick {
            if let Some(last) = self.last {
                self.count(since(last, tick), line.at);
            }
            self.last = Some(tick);
        }
        match line.event {
            None => return,
            Some(LogEvent::Opened) => {
                self.place = Place::Out;
                self.last = None;
            }
            Some(LogEvent::NoArea) => self.away = true,
            Some(LogEvent::Area { id, level, seed }) => self.enter(line.at, id, level, seed),
            Some(LogEvent::AreaName(name)) => match self.open.front_mut() {
                _ if std::mem::take(&mut self.away) => {}
                Some(OpenRun { run, .. })
                    if self.place == Place::Run && run.name.is_empty() && run.id != LABYRINTH =>
                {
                    run.name = name;
                }
                // the atlas, or a name that is known already
                _ => return,
            },
            Some(LogEvent::Afk(afk)) => self.afk = afk,
            Some(LogEvent::Death) => match self.open.front_mut() {
                Some(current) if self.place == Place::Run => current.run.deaths += 1,
                _ => return,
            },
            Some(LogEvent::LevelUp(level)) => match self.open.front_mut() {
                Some(current) if self.place == Place::Run => {
                    current.run.ups += 1;
                    current.run.reached = level;
                }
                _ => return,
            },
        }
        self.changed
            .extend(self.open.front().map(|open| open.run.clone()));
    }

    fn count(&mut self, ms: u64, at: i64) {
        let Some(OpenRun { run, .. }) = self.open.front_mut() else {
            return;
        };
        match self.place {
            _ if self.away => {}
            Place::Out | Place::Other => {}
            Place::Run | Place::Rest if self.afk => run.afk += ms,
            Place::Rest => run.rest += ms,
            Place::Run => {
                run.ms += ms;
                run.end = at;
            }
        }
    }

    fn enter(&mut self, at: i64, id: String, level: u32, seed: u32) {
        let from_run = self.place == Place::Run;
        self.place = place_of(&id, level);
        self.away = false;
        self.afk = false;
        if self.place != Place::Run {
            return;
        }
        let side_area = !id.starts_with("Map") || id.starts_with("MapSideArea");
        let area = (id, seed);
        if let Some(i) = self.open.iter().position(|o| o.areas.contains(&area)) {
            // back in the same map
            if i > 0 {
                self.changed.push(self.open[0].run.clone());
                let again = self.open.remove(i).expect("the position just found");
                self.open.push_front(again);
            }
        } else if from_run && side_area {
            self.open[0].areas.push(area);
        } else {
            self.changed
                .extend(self.open.front().map(|open| open.run.clone()));
            self.first.get_or_insert(at);
            self.open.push_front(OpenRun {
                run: Run {
                    start: at,
                    end: at,
                    id: if area.0.contains("Labyrinth_") {
                        LABYRINTH.into()
                    } else {
                        area.0.clone()
                    },
                    level,
                    ..Run::default()
                },
                areas: vec![area],
            });
            self.open.truncate(OPEN_RUNS);
        }
    }

    /// The run shown on the timer and whether its time goes on.
    fn current(&self) -> Option<(&Run, bool)> {
        let run = &self.open.front()?.run;
        Some((run, self.place == Place::Run && !self.afk && !self.away))
    }
}

/// The game writes a line every few minutes at least, so a longer silence is
/// a sleeping PC and does not count.
const SILENCE: u32 = 20 * 60 * 1000;

/// Time between two uptimes, which wrap after 49 days. A step back (a line
/// written out of order) comes out as a very long silence.
fn since(from: u32, to: u32) -> u64 {
    let ms = to.wrapping_sub(from);
    if ms > SILENCE {
        0
    } else {
        ms.into()
    }
}

/// `map-history.json`
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct History {
    enabled: bool,
    /// Local time the timer was turned on (or the statistics were deleted):
    /// what was played before is not taken from the log.
    since: i64,
    /// Sorted by `start`.
    runs: Vec<Run>,
}

impl History {
    /// `first`: the run the log was read from. Its beginning may be missing,
    /// so it must not count next to the complete one that is already known.
    fn upsert(&mut self, run: &Run, first: bool) -> bool {
        if run.end < self.since {
            return false;
        }
        let i = self.runs.partition_point(|r| r.start < run.start);
        let inside_known = i > 0 && self.runs[i - 1].end > run.start;
        match self.runs.get_mut(i) {
            Some(known) if known.start == run.start => {
                let changed = known != run;
                *known = run.clone();
                changed
            }
            _ if first && inside_known => false,
            _ => {
                self.runs.insert(i, run.clone());
                if self.runs.len() > MAX_RUNS {
                    self.runs.remove(0);
                }
                true
            }
        }
    }

    /// `Ok(None)`: the file is damaged and was moved away.
    fn load(path: &Path) -> std::io::Result<Option<Self>> {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(history) => Ok(Some(history)),
                Err(_) => {
                    // keep what may be saved by hand; when it cannot be moved
                    // it must not be written over either
                    std::fs::rename(path, path.with_extension("broken.json"))?;
                    Ok(None)
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Some(Self::default())),
            Err(err) => Err(err),
        }
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let partial = path.with_extension("json.new");
        let mut file = std::fs::File::create(&partial)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        // on the disk before it takes the place of the old one
        file.sync_all()?;
        drop(file);
        std::fs::rename(&partial, path)
    }
}

/// What the overlay shows, `MAIN->CLIENT::map-timer`.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct State {
    /// `off`, `no-game`, `no-log` (the running game has none) or `on`.
    status: &'static str,
    run: Option<Run>,
    /// The time goes on: in the map, not AFK, the game is open.
    running: bool,
}

enum Command {
    Enable(bool),
    Get,
    Clear,
    /// The app ends: write what is not in the file yet, then answer.
    Flush(Sender<()>),
}

/// Handle to the thread that reads the log. It sleeps while the timer is off.
pub struct MapTimer {
    commands: Sender<Command>,
}

impl MapTimer {
    pub fn start(
        game: Game,
        data_dir: &Path,
        server: Arc<ServerHandle>,
        windows: Arc<GameTracker>,
        logger: Arc<Logger>,
    ) -> Self {
        let (commands, receiver) = mpsc::channel();
        let path = data_dir.join(HISTORY_FILE);
        let service = Service {
            find_log: {
                let mut known: Option<(isize, PathBuf)> = None;
                Box::new(move || {
                    let hwnd = windows.hwnd(game)?;
                    if known.as_ref().is_none_or(|(of, _)| *of != hwnd) {
                        known = crate::game_window::exe_of_window(hwnd)
                            .and_then(|exe| client_log::log_of_exe(&exe))
                            .map(|log| (hwnd, log));
                    }
                    Some(known.as_ref().map(|(_, log)| log.clone()))
                })
            },
            send: Box::new(move |name, payload| {
                server.send_event(Target::Broadcast, IpcEvent::new(name, payload));
            }),
            logger,
            path,
            history: History::default(),
            loaded: false,
            enabled: false,
            look_at: Instant::now(),
            game_open: false,
            no_log: false,
            log: None,
            tracker: Tracker::new(),
            sent: None,
            save_at: None,
        };
        let name = format!("map-timer-{}", game.id());
        if let Err(err) = std::thread::Builder::new()
            .name(name)
            .spawn(move || service.run(&receiver))
        {
            log::error!("[map_timer] no thread: {err}");
        }
        Self { commands }
    }

    /// From `HostConfig.mapTimer`.
    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.commands.send(Command::Enable(enabled));
    }

    /// `CLIENT->MAIN::map-timer`
    pub fn on_client(&self, action: Option<&str>) {
        let command = match action {
            Some("get") => Command::Get,
            Some("clear") => Command::Clear,
            _ => return,
        };
        let _ = self.commands.send(command);
    }

    /// Writes the maps that are not in the history file yet. The app ends
    /// after this, so it waits for the thread, but not for long.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.commands.send(Command::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(QUIT_WAIT);
        }
    }
}

/// `None`: the game is not open. `Some(None)`: it has no log file.
type FindLog = Box<dyn FnMut() -> Option<Option<PathBuf>> + Send>;
type SendEvent = Box<dyn Fn(&str, serde_json::Value) + Send>;

struct Service {
    find_log: FindLog,
    send: SendEvent,
    logger: Arc<Logger>,
    path: PathBuf,
    history: History,
    /// The history file was read, or there is none. Until then `history` lacks
    /// the maps in it, so it must not be written over the file.
    loaded: bool,
    enabled: bool,
    look_at: Instant,
    game_open: bool,
    no_log: bool,
    log: Option<LogTail>,
    tracker: Tracker,
    sent: Option<State>,
    /// The history has maps that are not in its file yet.
    save_at: Option<Instant>,
}

impl Service {
    fn run(mut self, commands: &Receiver<Command>) {
        self.load();
        loop {
            let command = if self.enabled {
                let pause = if self.game_open && self.log.is_some() {
                    POLL
                } else {
                    LOOK_FOR_GAME
                };
                match commands.recv_timeout(pause) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return self.save_changes(),
                }
            } else {
                match commands.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            if let Some(command) = command {
                self.on_command(command);
            }
            if self.enabled {
                self.poll();
            }
        }
    }

    /// Reads the history file, once. When another program keeps it locked it is
    /// tried again before every save; the maps found meanwhile are added.
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        match History::load(&self.path) {
            Ok(Some(mut saved)) => {
                for run in &self.history.runs {
                    saved.upsert(run, false);
                }
                if self.history.enabled && !saved.enabled {
                    saved.enabled = true;
                    saved.since = self.history.since;
                }
                self.history = saved;
                self.loaded = true;
            }
            // damaged, and kept as a copy: start a new one
            Ok(None) => {
                self.logger.write(
                    "error [MapTimer] The statistics are damaged: kept as map-history.broken.json",
                );
                self.loaded = true;
            }
            Err(err) => self.logger.write(&format!(
                "error [MapTimer] The statistics could not be read: {err}"
            )),
        }
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Flush(done) => {
                self.save_changes();
                let _ = done.send(());
            }
            Command::Enable(enabled) => {
                self.load();
                if self.history.enabled != enabled {
                    self.history.enabled = enabled;
                    if enabled {
                        self.history.since = local_now();
                    }
                    self.save();
                }
                if self.enabled != enabled {
                    self.save_changes();
                    self.enabled = enabled;
                    self.log = None;
                    self.tracker = Tracker::new();
                    self.look_at = Instant::now();
                    if !enabled {
                        self.send_state(false);
                    }
                }
            }
            Command::Get => {
                self.send_runs(true, &self.history.runs);
                self.send_state(true);
            }
            Command::Clear => {
                // also the ones in a file that could not be read
                self.loaded = true;
                self.history.runs.clear();
                self.history.since = local_now();
                self.save();
                self.send_runs(true, &[]);
            }
        }
    }

    fn poll(&mut self) {
        let now = Instant::now();
        if now >= self.look_at {
            self.look_at = now + LOOK_FOR_GAME;
            self.look_for_game();
        }
        self.read();
        if self.save_at.is_some_and(|at| at <= now) {
            self.save();
        }
        self.send_state(false);
    }

    fn look_for_game(&mut self) {
        let found = (self.find_log)();
        if self.game_open && found.is_none() {
            self.save_changes();
        }
        self.game_open = found.is_some();
        let Some(found) = found else {
            // the last lines may still come: the file stays open
            return;
        };
        self.no_log = found.is_none();
        let Some(path) = found else {
            self.log = None;
            return;
        };
        if let Some(log) = self.log.as_mut().filter(|log| log.path() == path) {
            if log.check().is_err() {
                // moved or deleted: look for it again
                self.log = None;
            }
            return;
        }
        match LogTail::open(&path, CATCH_UP) {
            Ok(log) => {
                self.logger.write("info [MapTimer] Reading the game log.");
                self.log = Some(log);
                self.tracker = Tracker::new();
            }
            Err(err) => {
                self.no_log = true;
                self.logger.write(&format!(
                    "error [MapTimer] The game log cannot be opened: {err}"
                ));
                self.look_at += Duration::from_secs(30);
            }
        }
    }

    fn read(&mut self) {
        let Some(log) = &mut self.log else { return };
        let tracker = &mut self.tracker;
        let result = log.read(|line| {
            if let Some(line) = client_log::parse_line(line) {
                tracker.on_line(line);
            }
        });
        if result.is_err() {
            self.log = None;
        }
        let first = self.tracker.first;
        let mut changed: Vec<Run> = Vec::new();
        for run in std::mem::take(&mut self.tracker.changed) {
            if self.history.upsert(&run, first == Some(run.start)) {
                changed.retain(|r| r.start != run.start);
                changed.push(run);
            }
        }
        if !changed.is_empty() {
            self.save_at
                .get_or_insert_with(|| Instant::now() + SAVE_DELAY);
            self.send_runs(false, &changed);
        }
    }

    fn save_changes(&mut self) {
        if self.save_at.is_some() {
            self.save();
        }
    }

    fn save(&mut self) {
        let was_loaded = self.loaded;
        self.load();
        if self.loaded && !was_loaded {
            // the overlay has only the maps found since the start
            self.send_runs(true, &self.history.runs);
        }
        let saved = if self.loaded {
            self.history.save(&self.path)
        } else {
            Err(std::io::ErrorKind::WouldBlock.into())
        };
        self.save_at = None;
        if let Err(err) = saved {
            self.save_at = Some(Instant::now() + SAVE_DELAY);
            self.logger.write(&format!(
                "error [MapTimer] The statistics were not saved: {err}"
            ));
        }
    }

    fn send_runs(&self, reset: bool, runs: &[Run]) {
        (self.send)(EV_RUNS, serde_json::json!({ "reset": reset, "runs": runs }));
    }

    /// Only when something changed (the overlay counts the seconds itself),
    /// or on request.
    fn send_state(&mut self, requested: bool) {
        // what was left before the timer was turned on is not shown either
        let current = self
            .tracker
            .current()
            .filter(|(run, running)| *running || run.end >= self.history.since);
        let running = self.game_open && current.is_some_and(|(_, running)| running);
        let state = State {
            status: if !self.enabled {
                "off"
            } else if self.log.is_some() {
                "on"
            } else if self.no_log {
                "no-log"
            } else {
                "no-game"
            },
            run: current.map(|(run, _)| run.clone()),
            running,
        };
        let same = self.sent.as_ref().is_some_and(|sent| {
            let time_only = running && sent.running;
            let key = |s: &State| {
                s.run.clone().map(|run| Run {
                    ms: if time_only { 0 } else { run.ms },
                    end: 0,
                    rest: 0,
                    afk: 0,
                    ..run
                })
            };
            sent.status == state.status && sent.running == running && key(sent) == key(&state)
        });
        if same && !requested {
            return;
        }
        let mut shown = state.clone();
        if let (true, Some(run), Some(last)) = (running, &mut shown.run, self.tracker.last) {
            // the last line of the log is older than now
            run.ms += since(last, uptime());
        }
        (self.send)(EV_STATE, serde_json::json!(shown));
        self.sent = Some(state);
    }
}

/// The clock of the log's uptime column.
#[cfg(windows)]
fn uptime() -> u32 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
}

/// Now, as [`LogLine::at`].
#[cfg(windows)]
fn local_now() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    client_log::local_ms(
        t.wYear.into(),
        t.wMonth.into(),
        t.wDay.into(),
        (i64::from(t.wHour) * 60 + i64::from(t.wMinute)) * 60 + i64::from(t.wSecond),
    )
}

#[cfg(not(windows))]
fn uptime() -> u32 {
    0
}

#[cfg(not(windows))]
fn local_now() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    /// A log written by hand: every entry is (seconds since the start, text).
    fn log(entries: &[(u32, &str)]) -> String {
        let mut out = String::new();
        for &(at, text) in entries {
            let time = format!(
                "2026/12/20 {:02}:{:02}:{:02}",
                at / 3600,
                at / 60 % 60,
                at % 60
            );
            if text == "open" {
                out += &format!("{time} ***** LOG FILE OPENING *****\n");
                continue;
            }
            let tick = 1_000_000 + at * 1000;
            out += &format!("{time} {tick} 2caa05ff [INFO Client 13080] {text}\n");
        }
        out
    }

    fn track(log: &str) -> Tracker {
        let mut tracker = Tracker::new();
        for line in log.lines() {
            tracker.on_line(client_log::parse_line(line).unwrap());
        }
        tracker
    }

    /// (name, seconds in the map, in the hideout, AFK), oldest first.
    fn runs(tracker: &Tracker) -> Vec<(&str, u64, u64, u64)> {
        tracker
            .open
            .iter()
            .rev()
            .map(|o| &o.run)
            .map(|r| (r.name.as_str(), r.ms / 1000, r.rest / 1000, r.afk / 1000))
            .collect()
    }

    const HIDEOUT: &str = "Generating level 65 area \"HideoutBird\" with seed 1";
    const FLOTSAM: &str = "Generating level 80 area \"MapFlotsam\" with seed 34694868";
    const ISLE: &str = "Generating level 81 area \"ExpeditionLogBook_Tropical\" with seed 103";

    #[test]
    fn a_map_is_timed_with_its_trips_to_the_hideout() {
        let tracker = track(&log(&[
            (0, "open"),
            (1, "[SCENE] Set Source [(unknown)]"),
            (10, HIDEOUT),
            (10, "[SCENE] Set Source [Canal Hideout]"),
            (60, FLOTSAM),
            (60, "[SCENE] Set Source [(null)]"),
            (60, "[SCENE] Set Source [Flotsam]"),
            (100, "[SCENE] Set Source [Atlas]"),
            (101, "[SCENE] Set Source [Flotsam]"),
            // sells something and comes back
            (160, HIDEOUT),
            (160, "[SCENE] Set Source [Canal Hideout]"),
            (190, FLOTSAM),
            (190, "[SCENE] Set Source [Flotsam]"),
            (250, ": Exile has been slain."),
            (251, FLOTSAM),
            (255, ": Exile (Titan) is now level 93"),
            (290, HIDEOUT),
            (300, ISLE),
            (300, "[SCENE] Set Source [Lush Isle]"),
            (420, "[WINDOW] Lost focus"),
        ]));
        assert_eq!(
            runs(&tracker),
            [("Flotsam", 200, 40, 0), ("Lush Isle", 120, 0, 0)]
        );
        let flotsam = &tracker.open[1].run;
        assert_eq!((flotsam.deaths, flotsam.ups, flotsam.reached), (1, 1, 93));
        assert_eq!((flotsam.level, flotsam.end - flotsam.start), (80, 230_000));
        assert!(tracker.current().unwrap().1);
    }

    #[test]
    fn a_side_area_is_part_of_its_map() {
        let side = |id: &str| format!("Generating level 80 area \"{id}\" with seed 7");
        for id in ["Abyss_Depths2", "SettlersBossFallenStar", "MapSideArea3_1"] {
            let tracker = track(&log(&[
                (0, FLOTSAM),
                (0, "[SCENE] Set Source [Flotsam]"),
                (60, &side(id)),
                (60, "[SCENE] Set Source [Below]"),
                (90, HIDEOUT),
                (100, &side(id)),
                (130, FLOTSAM),
                (190, HIDEOUT),
            ]));
            assert_eq!(runs(&tracker), [("Flotsam", 180, 10, 0)], "{id}");
        }
        // from one map straight into the next
        let next = side("MapMesa");
        let tracker = track(&log(&[(0, FLOTSAM), (60, &next), (100, HIDEOUT)]));
        assert_eq!(runs(&tracker), [("", 60, 0, 0), ("", 40, 0, 0)]);
    }

    #[test]
    fn rooms_of_a_trial_are_one_run() {
        let room =
            |id: &str, seed: u32| format!("Generating level 83 area \"{id}\" with seed {seed}");
        let lab = [
            room("Labyrinth_Airlock", 1),
            room("EndGame_Labyrinth_OH_straight", 2),
            room("EndGame_Labyrinth_C_quad_door", 3),
            room("EndGame_Labyrinth_boss_1", 4),
        ];
        let tracker = track(&log(&[
            (0, &lab[0]),
            (10, &lab[1]),
            (10, "[SCENE] Set Source [Estate Walkways]"),
            (70, &lab[2]),
            (130, &lab[3]),
            (190, HIDEOUT),
        ]));
        assert_eq!(runs(&tracker), [("", 180, 0, 0)]);
        assert_eq!(tracker.open[0].run.id, LABYRINTH);
    }

    #[test]
    fn nothing_is_counted_while_away() {
        let tracker = track(&log(&[
            (0, FLOTSAM),
            (0, "[SCENE] Set Source [Flotsam]"),
            (
                60,
                ": AFK mode is now ON. Autoreply \"This player is AFK.\"",
            ),
            (600, ": AFK mode is now OFF."),
            (660, HIDEOUT),
            // in the character selection
            (670, "[SCENE] Set Source [(unknown)]"),
            (1000, HIDEOUT),
            // a window that hides the game
            (1010, "[SCENE] Set Source [(unknown)]"),
            (1020, "[SCENE] Set Source [Canal Hideout]"),
            (1030, "x"),
            // the PC sleeps
            (8000, "x"),
            // closed and started again
            (9000, "open"),
            (9001, "x"),
            (9030, HIDEOUT),
            (9040, FLOTSAM),
            (9050, "x"),
        ]));
        assert_eq!(runs(&tracker), [("Flotsam", 130, 40, 540)]);
        assert_eq!(tracker.current().map(|(_, running)| running), Some(true));
    }

    #[test]
    fn areas_are_sorted_into_maps_towns_and_the_campaign() {
        use Place::*;
        for (place, areas) in [
            (
                Run,
                &[
                    ("MapFlotsam", 65),
                    ("MapWorldsCrimsonTownship", 68),
                    ("MapHideoutLimestone_Claimable", 79),
                    ("MapUberBoss_Monolith", 82),
                    ("ExpeditionLogBook_Tropical", 81),
                    ("Conquerors_Castle_Ezomyte", 79),
                    ("Delirium_Act1Town", 79),
                    ("AfflictionTown10", 75),
                    ("Sanctum_4_Foyer_1", 80),
                    ("G3_10", 80),
                    ("MavenHub", 83),
                    ("HeistBunker9", 83),
                    ("DeepwaterEncounter", 83),
                    ("2_Labyrinth_boss_1", 68),
                    ("SomethingOfTheNextLeague", 80),
                ][..],
            ),
            (
                Rest,
                &[
                    ("HideoutBird", 65),
                    ("PlayerAtlasHideout", 65),
                    ("G1_town", 15),
                    ("P1_Town", 64),
                    ("2_11_endgame_town", 69),
                    ("G_Endgame_Town", 65),
                    ("HeistHub", 68),
                    ("Menagerie_Hub", 1),
                    ("IncursionHubEndgame", 81),
                    ("KalguuranSettlersLeague", 68),
                    ("Labyrinth_Airlock", 75),
                    ("MapUniqueMerchant03_Raft", 80),
                ],
            ),
            (
                Other,
                &[
                    ("1_1_2", 2),
                    ("2_10_2", 67),
                    ("G4_11_1a", 52),
                    ("P3_3", 64),
                    ("Sanctum_1_Foyer_1", 22),
                    ("Conquerors_Prison", 15),
                ],
            ),
        ] {
            for &(id, level) in areas {
                assert_eq!(place_of(id, level), place, "{id}");
            }
        }
    }

    type Sent = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

    /// The service without its thread, reading `dir/Client.txt`.
    fn service(dir: &Path) -> (Service, Sent) {
        let sent = Sent::default();
        let (out, log) = (sent.clone(), dir.join("Client.txt"));
        let path = dir.join(HISTORY_FILE);
        let service = Service {
            find_log: Box::new(move || Some(log.is_file().then(|| log.clone()))),
            send: Box::new(move |name, payload| out.lock().push((name.to_string(), payload))),
            logger: Logger::new(),
            history: History::default(),
            loaded: false,
            path,
            enabled: false,
            look_at: Instant::now(),
            game_open: false,
            no_log: false,
            log: None,
            tracker: Tracker::new(),
            sent: None,
            save_at: None,
        };
        (service, sent)
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("exile-lens-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn saved(dir: &Path) -> Vec<(String, u64)> {
        let history = History::load(&dir.join(HISTORY_FILE)).unwrap().unwrap();
        history
            .runs
            .into_iter()
            .map(|r| (r.name, r.ms / 1000))
            .collect()
    }

    #[test]
    fn maps_played_while_the_app_was_closed_are_added_once() {
        let dir = temp_dir("map-history");
        let file = dir.join("Client.txt");
        let mut played = vec![
            (0, "open"),
            (10, FLOTSAM),
            (10, "[SCENE] Set Source [Flotsam]"),
            (70, HIDEOUT),
            (80, ISLE),
            (80, "[SCENE] Set Source [Lush Isle]"),
            (100, "x"),
        ];
        std::fs::write(&file, log(&played)).unwrap();

        // turned on inside the second map, which is kept once it is left; the
        // first one is not looked up
        let (mut first, _) = service(&dir);
        first.on_command(Command::Enable(true));
        first.history.since = client_log::local_ms(2026, 12, 20, 90);
        first.save();
        first.poll();
        first.save_changes();
        assert_eq!(saved(&dir), []);
        assert_eq!(first.tracker.current().unwrap().0.name, "Lush Isle");
        drop(first);

        played.extend([
            (200, HIDEOUT),
            (210, "x"),
            (220, FLOTSAM),
            (280, HIDEOUT),
            (290, "x"),
        ]);
        let mesa = "Generating level 80 area \"MapMesa\" with seed 5";
        played.extend([
            (300, mesa),
            (300, "[SCENE] Set Source [Mesa]"),
            (330, HIDEOUT),
        ]);
        std::fs::write(&file, log(&played)).unwrap();
        let expected = [
            ("Flotsam".to_string(), 120),
            ("Lush Isle".to_string(), 120),
            ("Mesa".to_string(), 30),
        ];
        for _ in 0..2 {
            let (mut again, sent) = service(&dir);
            again.on_command(Command::Enable(true));
            again.poll();
            again.save_changes();
            assert_eq!(saved(&dir), expected);
            let (name, state) = sent.lock().last().cloned().unwrap();
            assert_eq!(name, EV_STATE);
            assert_eq!(state["status"], "on");
            assert_eq!(state["run"]["name"], "Mesa");
            assert_eq!(state["running"], false);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_log_read_from_inside_a_known_map_does_not_count_it_twice() {
        let mut history = History::default();
        let run = |start: i64, end: i64| Run {
            start,
            end,
            ..Run::default()
        };
        assert!(history.upsert(&run(100, 500), true));
        assert!(!history.upsert(&run(300, 500), true));
        assert!(history.upsert(&run(400, 450), false));
        assert!(history.upsert(&run(100, 600), false));
        assert_eq!(history.runs, [run(100, 600), run(400, 450)]);
    }

    /// A log with one finished map.
    fn one_map(dir: &Path) {
        let lines = [
            (0, "open"),
            (1, FLOTSAM),
            (1, "[SCENE] Set Source [Flotsam]"),
            (61, HIDEOUT),
            (62, "x"),
        ];
        std::fs::write(dir.join("Client.txt"), log(&lines)).unwrap();
    }

    fn old_map() -> History {
        History {
            enabled: true,
            since: 0,
            runs: vec![Run {
                start: 1000,
                end: 6000,
                name: "Mesa".into(),
                ms: 5000,
                ..Run::default()
            }],
        }
    }

    #[test]
    #[cfg(windows)]
    fn a_locked_history_is_not_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("map-locked");
        one_map(&dir);
        let path = dir.join(HISTORY_FILE);
        old_map().save(&path).unwrap();
        let before = std::fs::read(&path).unwrap();

        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let (mut service, sent) = service(&dir);
        service.on_command(Command::Enable(true));
        service.history.since = 0;
        service.poll();
        service.save();
        assert!(!service.loaded);
        assert!(service.save_at.is_some(), "it is tried again");
        drop(lock);
        assert_eq!(std::fs::read(&path).unwrap(), before);

        // free again: the old map and the new one, also in the overlay
        service.save();
        let names = |runs: &[(String, u64)]| -> Vec<String> {
            runs.iter().map(|(name, _)| name.clone()).collect()
        };
        assert_eq!(names(&saved(&dir)), ["Mesa", "Flotsam"]);
        assert!(service.save_at.is_none());
        let (name, runs) = sent.lock().last().cloned().unwrap();
        assert_eq!(name, EV_RUNS);
        assert_eq!(runs["reset"], true);
        assert_eq!(runs["runs"].as_array().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_history_is_kept_as_a_copy() {
        let dir = temp_dir("map-damaged");
        one_map(&dir);
        std::fs::write(dir.join(HISTORY_FILE), "{\"runs\": [").unwrap();
        let (mut service, _) = service(&dir);
        service.on_command(Command::Enable(true));
        service.history.since = 0;
        service.poll();
        service.save_changes();
        assert_eq!(saved(&dir), [("Flotsam".to_string(), 60)]);
        let kept = std::fs::read_to_string(dir.join("map-history.broken.json")).unwrap();
        assert_eq!(kept, "{\"runs\": [");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quitting_writes_the_last_maps() {
        let dir = temp_dir("map-quit");
        one_map(&dir);
        old_map().save(&dir.join(HISTORY_FILE)).unwrap();
        let (service, sent) = service(&dir);
        let (commands, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || service.run(&receiver));
        let timer = MapTimer { commands };
        timer.set_enabled(true);
        for _ in 0..200 {
            if sent.lock().iter().any(|(name, _)| name == EV_RUNS) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(saved(&dir).len(), 1);
        timer.flush();
        assert_eq!(saved(&dir).len(), 2);
        drop(timer);
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn off_means_the_log_is_not_opened() {
        let dir = temp_dir("map-off");
        std::fs::write(dir.join("Client.txt"), log(&[(0, "open"), (1, FLOTSAM)])).unwrap();
        let (mut service, sent) = service(&dir);
        service.on_command(Command::Enable(false));
        service.on_command(Command::Get);
        assert!(service.log.is_none());
        assert_eq!(sent.lock().last().unwrap().1["status"], "off");

        service.on_command(Command::Enable(true));
        service.poll();
        assert!(service.log.is_some());
        service.on_command(Command::Enable(false));
        assert!(service.log.is_none());
        assert_eq!(sent.lock().last().unwrap().1["status"], "off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_overlay_is_only_told_about_changes() {
        let dir = temp_dir("map-state");
        let file = dir.join("Client.txt");
        let mut lines = vec![
            (0, "open"),
            (1, FLOTSAM),
            (1, "[SCENE] Set Source [Flotsam]"),
        ];
        std::fs::write(&file, log(&lines)).unwrap();
        let (mut service, sent) = service(&dir);
        service.on_command(Command::Enable(true));
        service.history.since = 0;
        service.poll();
        let count = sent.lock().len();
        for at in 2..30 {
            lines.push((at, "[WINDOW] Lost focus"));
            std::fs::write(&file, log(&lines)).unwrap();
            service.poll();
        }
        assert_eq!(sent.lock().len(), count);
        lines.push((30, HIDEOUT));
        std::fs::write(&file, log(&lines)).unwrap();
        service.poll();
        let state = sent.lock().last().unwrap().1.clone();
        assert_eq!(
            (&state["running"], &state["run"]["ms"]),
            (&false.into(), &29_000.into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
