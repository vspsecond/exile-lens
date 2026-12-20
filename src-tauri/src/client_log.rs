//! The game's log file (`logs\Client.txt` next to the game's exe), read only
//! while the map timer is turned on (`map_timer.rs`).
//!
//! The file also holds the chat. Only the lines listed in [`LogEvent`] are
//! used: which area was entered, AFK mode, deaths, level ups and the game's
//! start. Every other line is dropped right here and character names are never
//! kept, so nothing of the chat leaves [`parse_line`].

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// What the map timer needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// A game was started.
    Opened,
    Area {
        id: String,
        level: u32,
        seed: u32,
    },
    /// Name of the area (or of the open atlas) in the language of the game.
    AreaName(String),
    /// No area on the screen: logged out, or a window that hides the game. An
    /// [`LogEvent::AreaName`] without a new area follows when it was a window.
    NoArea,
    Afk(bool),
    /// A character in the area died: the player's or one of the party.
    Death,
    LevelUp(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Wall clock in ms since 1970 as if local time were UTC: what the player's
    /// clock showed.
    pub at: i64,
    /// Windows' uptime in ms (wraps after 49 days); none on the first line.
    pub tick: Option<u32>,
    /// `None`: a line that only tells the game still runs.
    pub event: Option<LogEvent>,
}

/// `2026/12/20 07:03:37 51803234 2caa05ff [DEBUG Client 13080] <text>`
pub fn parse_line(line: &str) -> Option<LogLine> {
    let at = parse_time(line.get(..19)?)?;
    let rest = line.get(20..)?;
    if rest.starts_with("***** LOG FILE OPENING") {
        return Some(LogLine {
            at,
            tick: None,
            event: Some(LogEvent::Opened),
        });
    }
    let (tick, rest) = rest.split_once(' ')?;
    let text = rest
        .split_once(" [")
        .and_then(|(_, rest)| rest.split_once("] "))
        .map_or("", |(_, text)| text.trim_end());
    Some(LogLine {
        at,
        tick: Some(tick.parse().ok()?),
        event: parse_event(text),
    })
}

fn parse_event(text: &str) -> Option<LogEvent> {
    if let Some(rest) = text.strip_prefix("Generating level ") {
        let (level, rest) = rest.split_once(" area \"")?;
        let (id, seed) = rest.split_once("\" with seed ")?;
        return Some(LogEvent::Area {
            id: id.to_string(),
            level: level.parse().ok()?,
            seed: seed.parse().ok()?,
        });
    }
    if let Some(rest) = text.strip_prefix("[SCENE] Set Source [") {
        return match rest.strip_suffix(']')? {
            "(null)" => None,
            "(unknown)" => Some(LogEvent::NoArea),
            name => Some(LogEvent::AreaName(name.to_string())),
        };
    }
    // the game's own messages; chat starts with a name, "#", "$", "%", "&" or "@"
    parse_message(text.strip_prefix(": ")?)
}

/// English and Russian.
fn parse_message(text: &str) -> Option<LogEvent> {
    if text.starts_with("AFK mode is now ON") || text.starts_with("Режим \"отошёл\" включён")
    {
        Some(LogEvent::Afk(true))
    } else if text.starts_with("AFK mode is now OFF")
        || text.starts_with("Режим \"отошёл\" выключен")
    {
        Some(LogEvent::Afk(false))
    } else if text.ends_with(" has been slain.") || text.ends_with(" был повержен.") {
        Some(LogEvent::Death)
    } else if let Some((_, level)) = text.rsplit_once(") is now level ") {
        Some(LogEvent::LevelUp(level.parse().ok()?))
    } else if let Some((_, rest)) = text.rsplit_once(") достигает ") {
        Some(LogEvent::LevelUp(
            rest.strip_suffix(" уровня")?.parse().ok()?,
        ))
    } else {
        None
    }
}

/// `2026/12/20 07:03:37` in ms.
fn parse_time(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if [(4, b'/'), (7, b'/'), (10, b' '), (13, b':'), (16, b':')]
        .iter()
        .any(|&(i, c)| bytes[i] != c)
    {
        return None;
    }
    let n = |from: usize, to: usize| text.get(from..to)?.parse::<u32>().ok().map(i64::from);
    Some(local_ms(
        n(0, 4)?,
        n(5, 7)?,
        n(8, 10)?,
        (n(11, 13)? * 60 + n(14, 16)?) * 60 + n(17, 19)?,
    ))
}

/// Days since 1970 (proleptic Gregorian calendar) and seconds of the day in ms.
pub fn local_ms(year: i64, month: i64, day: i64, seconds: i64) -> i64 {
    // the year starts in March, so the leap day comes last
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days =
        y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + day
            - 1
            - 719_468;
    (days * 86_400 + seconds) * 1000
}

/// Follows a growing log file. The game keeps writing to it meanwhile.
pub struct LogTail {
    path: PathBuf,
    file: File,
    /// Up to here it was read; the file's own cursor is at the same place.
    pos: u64,
    buf: Vec<u8>,
    /// Start of a line whose end was not written yet.
    partial: Vec<u8>,
    /// Started inside the file: the first line may be cut.
    skip_line: bool,
}

/// More than this in one line is not a line of the game.
const MAX_LINE: usize = 64 * 1024;

impl LogTail {
    /// Starts `back` bytes before the end.
    pub fn open(path: &Path, back: u64) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let pos = file.metadata()?.len().saturating_sub(back);
        file.seek(SeekFrom::Start(pos))?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
            pos,
            buf: vec![0; 64 * 1024],
            partial: Vec::new(),
            skip_line: pos > 0,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Starts again when the file was emptied, or deleted and made again by the
    /// game. Once in a while is enough: it opens the file, [`LogTail::read`]
    /// only asks for the bytes after the last ones.
    pub fn check(&mut self) -> io::Result<()> {
        let mut file = File::open(&self.path)?;
        if file.metadata()?.len() < self.pos {
            *self = Self::open(&self.path, u64::MAX)?;
        } else {
            file.seek(SeekFrom::Start(self.pos))?;
            self.file = file;
        }
        Ok(())
    }

    /// Gives every line completed since the last call.
    pub fn read(&mut self, mut on_line: impl FnMut(&str)) -> io::Result<()> {
        loop {
            let n = self.file.read(&mut self.buf)?;
            if n == 0 {
                return Ok(());
            }
            self.pos += n as u64;
            let mut chunk = &self.buf[..n];
            while let Some(end) = chunk.iter().position(|&b| b == b'\n') {
                self.partial.extend_from_slice(&chunk[..end]);
                chunk = &chunk[end + 1..];
                if !std::mem::take(&mut self.skip_line) {
                    on_line(&String::from_utf8_lossy(&self.partial));
                }
                self.partial.clear();
            }
            self.partial.extend_from_slice(chunk);
            if self.partial.len() > MAX_LINE {
                self.partial.clear();
                self.skip_line = true;
            }
        }
    }
}

/// The log of the running game: standalone, Steam and Epic all keep it in
/// `logs` next to the exe.
pub fn log_of_exe(exe: &Path) -> Option<PathBuf> {
    let log = exe.parent()?.join("logs").join("Client.txt");
    log.is_file().then_some(log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn event(text: &str) -> Option<LogEvent> {
        parse_line(&format!(
            "2026/12/20 07:03:37 51803234 2caa05ff [INFO Client 13080] {text}"
        ))
        .expect("a line of the game")
        .event
    }

    #[test]
    fn times_are_the_ones_on_the_players_clock() {
        let at = |s: &str| {
            parse_line(&format!("{s} 1 a [INFO Client 1] x"))
                .unwrap()
                .at
        };
        assert_eq!(at("1970/01/01 00:00:00"), 0);
        assert_eq!(at("2000/03/01 00:00:00"), 951_868_800_000);
        assert_eq!(at("2026/12/20 07:03:37"), 1_797_750_217_000);
        assert_eq!(
            at("2028/03/01 00:00:00") - at("2028/02/28 23:59:59"),
            86_401_000
        );
    }

    #[test]
    fn reads_the_lines_it_needs() {
        use LogEvent::*;
        let area = |id: &str, level, seed| Area {
            id: id.into(),
            level,
            seed,
        };
        for (text, expected) in [
            (
                "Generating level 80 area \"MapFlotsam\" with seed 3469486813",
                area("MapFlotsam", 80, 3_469_486_813),
            ),
            (
                "[SCENE] Set Source [Lush Isle]",
                AreaName("Lush Isle".into()),
            ),
            (
                "[SCENE] Set Source [Буйный остров]",
                AreaName("Буйный остров".into()),
            ),
            ("[SCENE] Set Source [(unknown)]", NoArea),
            (
                ": AFK mode is now ON. Autoreply \"This player is AFK.\"",
                Afk(true),
            ),
            (": AFK mode is now OFF.", Afk(false)),
            (
                ": Режим \"отошёл\" включён. Авто-ответ \"Игрок отошёл.\".",
                Afk(true),
            ),
            (": Режим \"отошёл\" выключен.", Afk(false)),
            (": Exile has been slain.", Death),
            (": Изгнанник был повержен.", Death),
            (": Exile (Master at Arms) is now level 96", LevelUp(96)),
            (": Изгнанник (Титан) достигает 96 уровня", LevelUp(96)),
        ] {
            assert_eq!(event(text), Some(expected), "{text}");
        }
        assert_eq!(
            parse_line("2026/12/20 02:53:47 ***** LOG FILE OPENING *****")
                .unwrap()
                .event,
            Some(Opened)
        );
    }

    #[test]
    fn chat_is_never_taken_for_an_event() {
        for text in [
            "Player: he has been slain.",
            "#Player: AFK mode is now ON",
            "@From Player: : Exile (Titan) is now level 96",
            "$Trader: Generating level 80 area \"MapFlotsam\" with seed 1",
            "&<GUILD> Player: [SCENE] Set Source [Lush Isle]",
            "%Player: : Exile has been slain.",
            "[SCENE] Set Source [(null)]",
            "[WINDOW] Lost focus",
        ] {
            assert_eq!(event(text), None, "{text}");
        }
    }

    #[test]
    fn odd_lines_are_skipped() {
        for line in [
            "",
            "Callstack:",
            "2026/12/20",
            "Привет, это не строка журнала игры",
            "2026-12-20 07:03:37 51803234 2caa05ff [INFO Client 1] x",
        ] {
            assert_eq!(parse_line(line), None, "{line}");
        }
    }

    #[test]
    fn follows_the_file_from_a_whole_line_on() {
        let dir = std::env::temp_dir().join(format!("exile-lens-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Client.txt");
        std::fs::write(&path, "first\nsecond\nthird").unwrap();
        let read = |tail: &mut LogTail| {
            let mut lines = Vec::new();
            tail.read(|line| lines.push(line.to_string())).unwrap();
            lines
        };

        // 10 bytes back is inside "second"
        let mut tail = LogTail::open(&path, 10).unwrap();
        assert_eq!(read(&mut tail), Vec::<String>::new());
        let mut game = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        game.write_all(b" line\nhalf").unwrap();
        assert_eq!(read(&mut tail), ["third line"]);
        game.write_all(b" of it\n").unwrap();
        assert_eq!(read(&mut tail), ["half of it"]);
        drop(game);

        // the player emptied the file
        std::fs::write(&path, "new\n").unwrap();
        tail.check().unwrap();
        assert_eq!(read(&mut tail), ["new"]);
        // deleted, and the game made it again
        std::fs::remove_file(&path).unwrap();
        assert!(tail.check().is_err());
        std::fs::write(&path, "new\nagain\n").unwrap();
        tail.check().unwrap();
        assert_eq!(read(&mut tail), ["again"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
