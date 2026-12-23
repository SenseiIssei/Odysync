//! What each disk said about itself before, so that getting worse shows.
//!
//! A few readings per disk in a file beside the update history: one a week,
//! and one whenever something changed. Two things are followed, the disk's own
//! verdict and how much of its write endurance is used. Not the temperature,
//! which comes and goes, and not what is merely unknown: Windows shows the
//! wear only with administrator rights, and a reading without it proves
//! nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};
use odysync_core::error::Result;
use odysync_core::said::Said;
use serde::{Deserialize, Serialize};

use crate::device_health::{DiskHealth, HealthState, WEAR_END, WEAR_HIGH};

/// Readings kept of each disk.
const KEPT: usize = 24;

/// While nothing changes, one reading in this time is enough.
const EVERY: SignedDuration = SignedDuration::from_hours(7 * 24);

/// A disk that was not seen for this long is not coming back.
const FORGOTTEN: SignedDuration = SignedDuration::from_hours(365 * 24);

/// One reading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub at: Timestamp,
    /// The disk's own verdict, whatever its wear and temperature.
    pub reported: HealthState,
    pub wear_percent: Option<u32>,
}

/// A disk that is worse off than it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Worse {
    /// The first reading that showed it.
    pub since: Timestamp,
    pub said: Said,
}

/// Every disk by its key, the latest reading last.
type Record = BTreeMap<String, Vec<Reading>>;

/// The disk's own verdict, out of the sentence made from all that is known.
fn reported(said: &Said) -> HealthState {
    match said.id.as_str() {
        "disk.failing" => HealthState::Bad,
        "disk.warning" => HealthState::Warning,
        "disk.unknown" | "disk.unreadable" => HealthState::Unknown,
        _ => HealthState::Good,
    }
}

/// Add a reading, unless it says nothing new. Returns whether it was added.
fn add(readings: &mut Vec<Reading>, new: Reading) -> bool {
    if new.reported == HealthState::Unknown && new.wear_percent.is_none() {
        return false;
    }
    if let Some(last) = readings.last() {
        let verdict = readings
            .iter()
            .rev()
            .map(|r| r.reported)
            .find(|r| *r != HealthState::Unknown);
        let wear = readings.iter().rev().find_map(|r| r.wear_percent);
        let changed = (new.reported != HealthState::Unknown && Some(new.reported) != verdict)
            || (new.wear_percent.is_some() && new.wear_percent != wear);
        if !changed && new.at.duration_since(last.at) < EVERY {
            return false;
        }
    }
    readings.push(new);
    let excess = readings.len().saturating_sub(KEPT);
    readings.drain(..excess);
    true
}

/// Where the latest stretch of values at least as bad as the last one began,
/// with the better value before it. `None` when it was never better.
fn turned(values: &[(Timestamp, u32)], stage: impl Fn(u32) -> u32) -> Option<(Timestamp, u32)> {
    let (_, last) = values.last()?;
    let better = values.iter().rposition(|(_, v)| stage(*v) < stage(*last))?;
    Some((values[better + 1].0, values[better].1))
}

/// Whether the disk got worse, and since when.
fn worse(readings: &[Reading]) -> Option<Worse> {
    let verdicts: Vec<(Timestamp, u32)> = readings
        .iter()
        .filter_map(|r| {
            let rank = match r.reported {
                HealthState::Good => 0,
                HealthState::Warning => 1,
                HealthState::Bad => 2,
                HealthState::Unknown => return None,
            };
            Some((r.at, rank))
        })
        .collect();
    if let Some((since, _)) = turned(&verdicts, |rank| rank) {
        let said = Said::new(
            "disk.worse.reported",
            "The disk reports problems it did not report before.",
        );
        return Some(Worse { since, said });
    }

    let wear: Vec<(Timestamp, u32)> = readings
        .iter()
        .filter_map(|r| Some((r.at, r.wear_percent?)))
        .collect();
    let stage = |percent: u32| u32::from(percent >= WEAR_HIGH) + u32::from(percent >= WEAR_END);
    let (since, before) = turned(&wear, stage)?;
    let said = Said::new(
        "disk.worse.wear",
        "The used-up share of the write endurance went from {before}% to {percent}%.",
    )
    .with("before", before)
    .with("percent", wear.last()?.1);
    Some(Worse { since, said })
}

fn path() -> PathBuf {
    odysync_core::history::history_path().with_file_name("disk-health.json")
}

/// Unreadable is empty: the readings start anew.
fn load(path: &Path) -> Record {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(path: &Path, record: &Record) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let written = path.with_extension("json.tmp");
    std::fs::write(&written, serde_json::to_vec(record)?)?;
    Ok(std::fs::rename(written, path)?)
}

/// Write down how the disks are and fill in how they were. That this fails is
/// no reason to keep the readings of today from anybody.
pub(crate) fn follow(disks: &mut [DiskHealth]) {
    follow_in(&path(), disks, Timestamp::now());
}

fn follow_in(path: &Path, disks: &mut [DiskHealth], now: Timestamp) {
    let mut record = load(path);
    let known = record.len();
    record.retain(|_, readings| {
        readings
            .last()
            .is_some_and(|r| now.duration_since(r.at) < FORGOTTEN)
    });
    let mut changed = record.len() != known;

    let keys: Vec<String> = disks.iter().map(|d| d.key.clone()).collect();
    for disk in disks {
        // Two that cannot be told apart would get each other's past.
        if keys.iter().filter(|k| **k == disk.key).count() > 1 {
            continue;
        }
        let new = Reading {
            at: now,
            reported: reported(&disk.said),
            wear_percent: disk.wear_percent,
        };
        let readings = record.entry(disk.key.clone()).or_default();
        changed |= add(readings, new);
        disk.worse = worse(readings);
        disk.history.clone_from(readings);
    }
    record.retain(|_, readings| !readings.is_empty());

    if changed && let Err(e) = save(path, &record) {
        tracing::warn!("could not write down the state of the disks: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HealthState::{Bad, Good, Unknown, Warning};

    fn day(n: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + n * 24 * 3600).unwrap()
    }

    fn reading(at: i64, reported: HealthState, wear_percent: Option<u32>) -> Reading {
        Reading {
            at: day(at),
            reported,
            wear_percent,
        }
    }

    fn all(list: &[(i64, HealthState, Option<u32>)]) -> Vec<Reading> {
        let mut readings = Vec::new();
        for (at, reported, wear) in list {
            add(&mut readings, reading(*at, *reported, *wear));
        }
        readings
    }

    #[test]
    fn one_reading_a_week_unless_something_changed() {
        let kept = |list: &[_]| all(list).iter().map(|r| r.at).collect::<Vec<_>>();
        let quiet = [
            (0, Good, None),
            (1, Good, None),
            (6, Good, None),
            (7, Good, None),
        ];
        assert_eq!(kept(&quiet), [day(0), day(7)]);
        assert_eq!(
            kept(&[
                (0, Good, Some(3)),
                (1, Good, Some(4)),
                (2, Warning, Some(4))
            ]),
            [day(0), day(1), day(2)]
        );
        // Without administrator rights in between: nothing changed.
        assert_eq!(
            kept(&[(0, Good, Some(3)), (1, Good, None), (2, Good, Some(3))]),
            [day(0)]
        );
        assert!(kept(&[(0, Unknown, None)]).is_empty());
    }

    #[test]
    fn only_so_many_are_kept() {
        let many: Vec<_> = (0..40).map(|n| (n * 7, Good, None)).collect();
        let readings = all(&many);
        assert_eq!(readings.len(), KEPT);
        assert_eq!(readings.last().unwrap().at, day(39 * 7));
    }

    #[test]
    fn a_worse_verdict_shows_since_it_turned() {
        let got = worse(&all(&[
            (0, Good, None),
            (7, Warning, None),
            (14, Unknown, Some(5)),
            (21, Warning, None),
        ]))
        .unwrap();
        assert_eq!(
            (got.since, got.said.id.as_str()),
            (day(7), "disk.worse.reported")
        );
        // From bad to worse is a new turn.
        let list = all(&[(0, Good, None), (7, Warning, None), (14, Bad, None)]);
        assert_eq!(worse(&list).unwrap().since, day(14));
    }

    #[test]
    fn what_was_always_so_or_is_over_is_not_worse() {
        assert_eq!(worse(&[]), None);
        assert_eq!(worse(&all(&[(0, Bad, None), (7, Bad, None)])), None);
        assert_eq!(
            worse(&all(&[
                (0, Good, None),
                (7, Warning, None),
                (8, Good, None)
            ])),
            None
        );
        assert_eq!(worse(&all(&[(0, Bad, None), (7, Warning, None)])), None);
    }

    #[test]
    fn ordinary_wear_is_no_news_until_it_matters() {
        assert_eq!(
            worse(&all(&[(0, Good, Some(3)), (90, Good, Some(40))])),
            None
        );
        let got = worse(&all(&[
            (0, Good, Some(78)),
            (30, Good, Some(81)),
            (60, Good, None),
            (90, Good, Some(84)),
        ]))
        .unwrap();
        assert_eq!(got.since, day(30));
        assert_eq!(got.said.id, "disk.worse.wear");
        assert_eq!(got.said.args["before"], 78);
        assert_eq!(got.said.args["percent"], 84);
    }

    fn disk(key: &str, id: &str) -> DiskHealth {
        DiskHealth {
            key: key.into(),
            name: "d".into(),
            kind: "SSD".into(),
            size_bytes: 1,
            state: Good,
            summary: String::new(),
            said: Said::new(id, ""),
            temperature_c: None,
            wear_percent: None,
            power_on_hours: None,
            history: Vec::new(),
            worse: None,
        }
    }

    #[test]
    fn the_past_comes_back_from_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new").join("disk-health.json");
        follow_in(
            &path,
            &mut [disk("a", "disk.hot"), disk("b", "disk.healthy")],
            day(0),
        );

        let mut later = [disk("a", "disk.failing"), disk("b", "disk.healthy")];
        follow_in(&path, &mut later, day(1));
        assert_eq!(later[0].history.len(), 2);
        assert_eq!(later[0].worse.as_ref().unwrap().since, day(1));
        assert_eq!(later[1].worse, None);

        // Neither a damaged file nor a disk that is long gone stays.
        follow_in(&path, &mut [disk("b", "disk.healthy")], day(400));
        assert_eq!(load(&path).keys().collect::<Vec<_>>(), ["b"]);
        std::fs::write(&path, "{").unwrap();
        let mut anew = [disk("b", "disk.healthy")];
        follow_in(&path, &mut anew, day(401));
        assert_eq!(anew[0].history.len(), 1);
    }

    #[test]
    fn disks_that_cannot_be_told_apart_have_no_past() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disk-health.json");
        let mut twins = [disk("a", "disk.healthy"), disk("a", "disk.failing")];
        follow_in(&path, &mut twins, day(0));
        assert!(twins.iter().all(|d| d.history.is_empty()));
        assert!(load(&path).is_empty());
    }
}
