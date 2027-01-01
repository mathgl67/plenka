// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How long the work takes.
//!
//! Work is timed in jobs (a frame measured, a preview, the frame view's
//! render, a frame exported) made of stages (the scan read, the deskew, the
//! grain…): [`job`] and [`stage`] return guards that record when they are
//! dropped. A stage belongs to the job open on its thread ([`Job::enter`]
//! carries it to another thread).
//!
//! The records stay in memory for the interface's Performance window
//! ([`recent`], [`running`]); with `PLENKA_TRACE` set each is printed on
//! stderr; once [`write_to`] names a folder, they are appended there as JSON
//! lines, a file a day, kept [`KEEP_DAYS`] days, which `plenka dev perf`
//! sums up ([`summary`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many records are kept in memory.
const RECENT: usize = 4000;

/// How long the statistics files are kept, days.
pub const KEEP_DAYS: u64 = 14;

/// How a job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    /// Stopped: by the user, or because what it was for changed.
    Stopped,
    Failed,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Done => "done",
            Status::Stopped => "stopped",
            Status::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Status {
        match s {
            "stopped" => Status::Stopped,
            "failed" => Status::Failed,
            _ => Status::Done,
        }
    }
}

/// The stage name of a job's own record: the whole job.
pub const TOTAL: &str = "total";

/// A stage timed, or a whole job ([`TOTAL`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// When it ended, seconds since the Unix epoch.
    pub unix: f64,
    /// Its job's number (0: none).
    pub job: u64,
    /// Its job's kind ("measure", "preview", "view", "ring", "export",
    /// "scan", "scan-write"…;
    /// empty without a job).
    pub kind: String,
    /// The frame its job works on (index in the roll).
    pub frame: Option<usize>,
    pub stage: String,
    pub ms: f64,
    /// The pixels it worked on (0: unknown).
    pub pixels: u64,
    pub status: Status,
    /// Where it ran: "cpu" or "gpu".
    pub engine: String,
}

impl Record {
    /// Milliseconds per million pixels, when the pixels are known.
    pub fn ms_per_mpx(&self) -> Option<f64> {
        (self.pixels > 0).then_some(self.ms / (self.pixels as f64 / 1e6))
    }

    /// As a JSON object, on one line.
    pub fn json(&self) -> String {
        let frame = self.frame.map_or("null".to_string(), |f| f.to_string());
        format!(
            "{{\"unix\":{:.3},\"job\":{},\"kind\":{},\"frame\":{frame},\"stage\":{},\"ms\":{:.3},\"px\":{},\"status\":\"{}\",\"engine\":{}}}",
            self.unix,
            self.job,
            quoted(&self.kind),
            quoted(&self.stage),
            self.ms,
            self.pixels,
            self.status.name(),
            quoted(&self.engine)
        )
    }

    /// A record read back from [`Record::json`]'s line; None for another
    /// line (a session's header).
    pub fn parse(line: &str) -> Option<Record> {
        let fields = parse_object(line)?;
        let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let num = |k: &str| match get(k) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        };
        let text = |k: &str| match get(k) {
            Some(Value::Text(s)) => s.clone(),
            _ => String::new(),
        };
        Some(Record {
            unix: num("unix")?,
            job: num("job")? as u64,
            kind: text("kind"),
            frame: num("frame").map(|f| f as usize),
            stage: match get("stage") {
                Some(Value::Text(s)) => s.clone(),
                _ => return None,
            },
            ms: num("ms")?,
            pixels: num("px").unwrap_or(0.0) as u64,
            status: Status::parse(&text("status")),
            engine: text("engine"),
        })
    }
}

/// A job under way, for the Performance window.
#[derive(Clone, Debug)]
pub struct Running {
    pub job: u64,
    pub kind: &'static str,
    pub frame: Option<usize>,
    pub started: Instant,
}

/// The statistics file being written.
struct Writer {
    dir: PathBuf,
    day: String,
    file: Option<std::fs::File>,
}

struct State {
    recent: VecDeque<Record>,
    running: Vec<Running>,
    writer: Option<Writer>,
    /// What the session's header says about the graphics card.
    gpu: Option<String>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { recent: VecDeque::new(), running: Vec::new(), writer: None, gpu: None }));
static NEXT_JOB: AtomicU64 = AtomicU64::new(1);
/// Bumped at each record: the window redraws only on a change.
static CHANGES: AtomicU64 = AtomicU64::new(0);
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("PLENKA_TRACE").is_some());

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The job open on a thread.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    id: u64,
    kind: &'static str,
    frame: Option<usize>,
}

thread_local! {
    static CURRENT: Cell<Option<Ctx>> = const { Cell::new(None) };
}

/// A job timed from its start until dropped; stages timed meanwhile on its
/// thread are its.
pub struct Job {
    ctx: Ctx,
    start: Instant,
    pixels: Cell<u64>,
    status: Cell<Status>,
    previous: Option<Ctx>,
}

/// Open a job of `kind` on frame `frame` (index in the roll).
pub fn job(kind: &'static str, frame: Option<usize>) -> Job {
    let ctx = Ctx { id: NEXT_JOB.fetch_add(1, Ordering::Relaxed), kind, frame };
    let previous = CURRENT.with(|c| c.replace(Some(ctx)));
    state().running.push(Running { job: ctx.id, kind, frame, started: Instant::now() });
    CHANGES.fetch_add(1, Ordering::Relaxed);
    Job { ctx, start: Instant::now(), pixels: Cell::new(0), status: Cell::new(Status::Done), previous }
}

impl Job {
    /// The pixels of the frame worked on, for the job's record.
    pub fn pixels(&self, px: usize) {
        self.pixels.set(px as u64);
    }

    /// How the job ends, from its result: stopped if it was cancelled.
    pub fn outcome<T>(&self, result: &anyhow::Result<T>) {
        self.status.set(match result {
            Ok(_) => Status::Done,
            Err(e) if e.downcast_ref::<crate::progress::Cancelled>().is_some() => Status::Stopped,
            Err(_) => Status::Failed,
        });
    }

    /// Mark it stopped.
    pub fn stopped(&self) {
        self.status.set(Status::Stopped);
    }

    /// The job, to carry to another thread ([`Ctx::enter`]).
    pub fn ctx(&self) -> Ctx {
        self.ctx
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        CURRENT.with(|c| c.set(self.previous));
        state().running.retain(|r| r.job != self.ctx.id);
        let (ctx, pixels, status) = (self.ctx, self.pixels.get(), self.status.get());
        record(Some(ctx), TOTAL, self.start.elapsed(), pixels, status, "cpu");
    }
}

/// The job open on this thread, to carry to another.
pub fn current() -> Option<Ctx> {
    CURRENT.with(Cell::get)
}

/// Inside [`Ctx::enter`]'s closure, the job is open on this thread too.
impl Ctx {
    pub fn enter<R>(self, f: impl FnOnce() -> R) -> R {
        /// Puts the thread's job back, also when `f` panics.
        struct Restore(Option<Ctx>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.with(|c| c.set(self.0));
            }
        }
        let _restore = Restore(CURRENT.with(|c| c.replace(Some(self))));
        f()
    }
}

/// Run `f` with `ctx` (if any) open on this thread.
pub fn within<R>(ctx: Option<Ctx>, f: impl FnOnce() -> R) -> R {
    match ctx {
        Some(c) => c.enter(f),
        None => f(),
    }
}

/// A stage timed until dropped.
pub struct Stage {
    name: &'static str,
    pixels: u64,
    start: Instant,
    engine: &'static str,
}

/// Time stage `name`, working on `pixels` pixels.
pub fn stage(name: &'static str, pixels: usize) -> Stage {
    Stage { name, pixels: pixels as u64, start: Instant::now(), engine: "cpu" }
}

impl Stage {
    pub fn engine(mut self, engine: &'static str) -> Stage {
        self.engine = engine;
        self
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        record(current(), self.name, self.start.elapsed(), self.pixels, Status::Done, self.engine);
    }
}

/// Time `f` as stage `name`.
pub fn timed<R>(name: &'static str, pixels: usize, f: impl FnOnce() -> R) -> R {
    let _s = stage(name, pixels);
    f()
}

/// Record a stage of the job open on this thread, measured elsewhere (the
/// scanner's driver).
pub fn measured(name: &'static str, took: Duration, pixels: usize) {
    record(current(), name, took, pixels as u64, Status::Done, "cpu");
}

/// Record a time measured elsewhere (from a change to what shows it) as a
/// job of its own: `kind`, stage `stage`, on `frame`.
pub fn lapse(kind: &'static str, stage: &'static str, frame: Option<usize>, took: Duration) {
    let ctx = Ctx { id: NEXT_JOB.fetch_add(1, Ordering::Relaxed), kind, frame };
    record(Some(ctx), stage, took, 0, Status::Done, "cpu");
}

fn record(ctx: Option<Ctx>, stage: &'static str, took: Duration, pixels: u64, status: Status, engine: &'static str) {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let r = Record {
        unix,
        job: ctx.map_or(0, |c| c.id),
        kind: ctx.map_or("", |c| c.kind).to_string(),
        frame: ctx.and_then(|c| c.frame),
        stage: stage.to_string(),
        ms: took.as_secs_f64() * 1e3,
        pixels,
        status,
        engine: engine.to_string(),
    };
    if *TRACE {
        crate::progress::tell(&format!("perf: {}\n", r.describe()));
    }
    let mut s = state();
    let State { writer, gpu, .. } = &mut *s;
    if let Some(w) = writer.as_mut() {
        w.append(&r, gpu.as_deref());
    }
    if s.recent.len() == RECENT {
        s.recent.pop_front();
    }
    s.recent.push_back(r);
    drop(s);
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

impl Record {
    /// One line for a person.
    pub fn describe(&self) -> String {
        let mut s = String::new();
        if !self.kind.is_empty() {
            let _ = write!(s, "{} #{} ", self.kind, self.job);
        }
        if let Some(f) = self.frame {
            let _ = write!(s, "frame {} ", f + 1);
        }
        let _ = write!(s, "{} {:.1} ms", self.stage, self.ms);
        if self.pixels > 0 {
            let _ = write!(s, " ({:.1} Mpx)", self.pixels as f64 / 1e6);
        }
        if self.status != Status::Done {
            let _ = write!(s, " {}", self.status.name());
        }
        if self.engine != "cpu" {
            let _ = write!(s, " on {}", self.engine);
        }
        s
    }
}

/// The newest records, oldest first.
pub fn recent() -> Vec<Record> {
    state().recent.iter().cloned().collect()
}

/// The jobs under way, oldest first.
pub fn running() -> Vec<Running> {
    state().running.clone()
}

/// A number that changes with each record or job.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

/// Forget the records kept in memory.
pub fn clear() {
    state().recent.clear();
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// Name the graphics card for the sessions' headers.
pub fn set_gpu(name: Option<String>) {
    state().gpu = name;
}

/// The statistics folder: `perf/` in the user's configuration folder.
pub fn default_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::config::dir()?.join("perf"))
}

/// Append the records to files in `dir` from now on (None: stop), after
/// removing the files older than [`KEEP_DAYS`].
pub fn write_to(dir: Option<&Path>) {
    let mut s = state();
    s.writer = dir.map(|d| {
        prune(d, KEEP_DAYS);
        Writer { dir: d.to_path_buf(), day: String::new(), file: None }
    });
}

/// Whether the records go to files, and where.
pub fn writing() -> Option<PathBuf> {
    state().writer.as_ref().map(|w| w.dir.clone())
}

/// Remove the statistics files of `dir` older than `days`.
fn prune(dir: &Path, days: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let limit = Duration::from_secs(days * 86400);
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > limit);
        if old && e.path().extension().is_some_and(|x| x == "jsonl") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl Writer {
    /// Append `r` to today's file; a new file starts with the session's
    /// header. Errors are ignored: statistics never stop the work.
    fn append(&mut self, r: &Record, gpu: Option<&str>) {
        let now = SystemTime::now();
        let date = crate::tiff::exif_date(now);
        let day = date[..10].replace(':', "-");
        if day != self.day || self.file.is_none() {
            self.day = day;
            let _ = std::fs::create_dir_all(&self.dir);
            let path = self.dir.join(format!("{}.jsonl", self.day));
            self.file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
            if let Some(f) = self.file.as_mut() {
                let _ = writeln!(f, "{}", session_header(&date, gpu));
            }
        }
        if let Some(f) = self.file.as_mut() {
            let _ = writeln!(f, "{}", r.json());
        }
    }
}

/// The machine, as a JSON line opening a session.
fn session_header(date: &str, gpu: Option<&str>) -> String {
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    let ram = memory_mb().map_or("null".to_string(), |m| m.to_string());
    let gpu = gpu.map_or("null".to_string(), quoted);
    format!(
        "{{\"session\":{},\"version\":{},\"os\":{},\"cores\":{cores},\"threads\":{},\"ram_mb\":{ram},\"gpu\":{gpu},\"simd\":{}}}",
        quoted(date),
        quoted(crate::VERSION),
        quoted(std::env::consts::OS),
        rayon::current_num_threads(),
        quoted(plenka_filmscan::simd::level().name())
    )
}

/// The machine's memory, MiB, where it can be read.
pub fn memory_mb() -> Option<u64> {
    meminfo("MemTotal:")
}

/// The memory free for use, MiB, where it can be read.
pub fn available_mb() -> Option<u64> {
    meminfo("MemAvailable:")
}

fn meminfo(key: &str) -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with(key))?;
    let kb: u64 = line[key.len()..].trim().trim_end_matches("kB").trim().parse().ok()?;
    Some(kb / 1024)
}

/// `s` as a JSON string.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A value of the flat JSON objects written here.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Null,
}

/// The fields of a flat JSON object (strings, numbers, null, booleans as
/// numbers), as written here; None if the line is something else.
pub fn parse_object(line: &str) -> Option<Vec<(String, Value)>> {
    let mut chars = line.trim().chars().peekable();
    let skip = |c: &mut std::iter::Peekable<std::str::Chars>| {
        while c.peek().is_some_and(|c| c.is_whitespace()) {
            c.next();
        }
    };
    let string = |c: &mut std::iter::Peekable<std::str::Chars>| -> Option<String> {
        if c.next()? != '"' {
            return None;
        }
        let mut s = String::new();
        loop {
            match c.next()? {
                '"' => return Some(s),
                '\\' => match c.next()? {
                    'n' => s.push('\n'),
                    'u' => {
                        let hex: String = (0..4).filter_map(|_| c.next()).collect();
                        s.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => s.push(other),
                },
                ch => s.push(ch),
            }
        }
    };
    if chars.next()? != '{' {
        return None;
    }
    let mut fields = Vec::new();
    loop {
        skip(&mut chars);
        if chars.peek() == Some(&'}') {
            return Some(fields);
        }
        let key = string(&mut chars)?;
        skip(&mut chars);
        if chars.next()? != ':' {
            return None;
        }
        skip(&mut chars);
        let value = match chars.peek()? {
            '"' => Value::Text(string(&mut chars)?),
            _ => {
                let word: String = std::iter::from_fn(|| chars.next_if(|c| !matches!(c, ',' | '}') && !c.is_whitespace())).collect();
                match word.as_str() {
                    "null" => Value::Null,
                    "true" => Value::Number(1.0),
                    "false" => Value::Number(0.0),
                    w => Value::Number(w.parse().ok()?),
                }
            }
        };
        fields.push((key, value));
        skip(&mut chars);
        match chars.next()? {
            ',' => {}
            '}' => return Some(fields),
            _ => return None,
        }
    }
}

/// The figures of one stage of one kind of job.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: String,
    pub stage: String,
    pub count: usize,
    pub median: f64,
    pub p90: f64,
    pub total: f64,
    /// The median of milliseconds per million pixels.
    pub per_mpx: Option<f64>,
    pub stopped: usize,
}

/// The records summed up by kind of job and stage, completed stages only
/// in the times (stopped jobs counted apart), in order of first appearance.
pub fn summary(records: &[Record]) -> Vec<Row> {
    let mut keys: Vec<(String, String)> = Vec::new();
    for r in records {
        let k = (r.kind.clone(), r.stage.clone());
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.into_iter()
        .map(|(kind, stage)| {
            let of: Vec<&Record> = records.iter().filter(|r| r.kind == kind && r.stage == stage).collect();
            let done: Vec<&Record> = of.iter().copied().filter(|r| r.status == Status::Done).collect();
            let mut ms: Vec<f64> = done.iter().map(|r| r.ms).collect();
            ms.sort_by(f64::total_cmp);
            let mut per: Vec<f64> = done.iter().filter_map(|r| r.ms_per_mpx()).collect();
            per.sort_by(f64::total_cmp);
            let at = |v: &[f64], q: f64| if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f64 * q).round() as usize] };
            Row {
                count: done.len(),
                median: at(&ms, 0.5),
                p90: at(&ms, 0.9),
                total: ms.iter().sum(),
                per_mpx: (!per.is_empty()).then(|| at(&per, 0.5)),
                stopped: of.iter().filter(|r| r.status == Status::Stopped).count(),
                kind,
                stage,
            }
        })
        .collect()
}

/// The summary as a table of text.
pub fn summary_text(rows: &[Row]) -> String {
    let mut s = format!("{:<10} {:<16} {:>6} {:>10} {:>10} {:>11} {:>9} {:>7}\n", "job", "stage", "count", "median ms", "p90 ms", "total s", "ms/Mpx", "stopped");
    for r in rows {
        let per = r.per_mpx.map_or("-".to_string(), |p| format!("{p:.1}"));
        let kind = if r.kind.is_empty() { "-" } else { &r.kind };
        let _ = writeln!(s, "{kind:<10} {:<16} {:>6} {:>10.1} {:>10.1} {:>11.2} {per:>9} {:>7}", r.stage, r.count, r.median, r.p90, r.total / 1e3, r.stopped);
    }
    s
}

/// The records of statistics files (or folders of them), sessions' headers
/// left out; and those headers.
pub fn read(paths: &[PathBuf]) -> anyhow::Result<(Vec<Record>, Vec<String>)> {
    let mut files = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
            inside.sort();
            files.extend(inside);
        } else {
            files.push(p.clone());
        }
    }
    let (mut records, mut sessions) = (Vec::new(), Vec::new());
    for f in files {
        let text = std::fs::read_to_string(&f).map_err(|e| anyhow::anyhow!("read {}: {e}", f.display()))?;
        for line in text.lines() {
            match Record::parse(line) {
                Some(r) => records.push(r),
                None if line.contains("\"session\"") => sessions.push(line.to_string()),
                None => {}
            }
        }
    }
    Ok((records, sessions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_written_and_read_back() {
        let r = Record { unix: 1.5, job: 3, kind: "view".into(), frame: Some(2), stage: "grain \"x\"".into(), ms: 12.25, pixels: 2_000_000, status: Status::Stopped, engine: "cpu".into() };
        assert_eq!(Record::parse(&r.json()), Some(r.clone()));
        let none = Record { frame: None, kind: String::new(), ..r };
        assert_eq!(Record::parse(&none.json()), Some(none));
        assert_eq!(Record::parse(&session_header("2026:12:20 10:00:00", Some("Intel"))), None);
        assert_eq!(parse_object("{\"a\": 1, \"b\": \"\\u0041\", \"c\": null}").unwrap()[1].1, Value::Text("A".into()));
        assert!(parse_object("not json").is_none());
    }

    #[test]
    fn a_panic_inside_a_job_s_context_gives_the_thread_its_job_back() {
        std::thread::spawn(|| {
            let outer = job("test-perf-unwind", None);
            let inner = Ctx { id: u64::MAX, kind: "gone", frame: None };
            assert!(std::panic::catch_unwind(|| inner.enter(|| panic!("in a stage"))).is_err());
            assert_eq!(current().map(|c| c.id), Some(outer.ctx.id));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn jobs_hold_their_stages_and_are_summed_up() {
        let id = {
            let j = job("test-perf", Some(4));
            j.pixels(1_000_000);
            timed("step", 1_000_000, || std::thread::sleep(Duration::from_millis(2)));
            // On another thread, carried.
            let ctx = j.ctx();
            std::thread::spawn(move || ctx.enter(|| drop(stage("elsewhere", 0)))).join().unwrap();
            assert!(running().iter().any(|r| r.job == j.ctx.id));
            j.outcome::<()>(&Err(crate::progress::Cancelled.into()));
            j.ctx.id
        };
        assert!(running().iter().all(|r| r.job != id));
        let mine: Vec<Record> = recent().into_iter().filter(|r| r.job == id).collect();
        let stages: Vec<&str> = mine.iter().map(|r| r.stage.as_str()).collect();
        assert_eq!(stages, ["step", "elsewhere", TOTAL]);
        assert!(mine.iter().all(|r| r.kind == "test-perf" && r.frame == Some(4)));
        assert!(mine[0].ms >= 2.0);
        assert_eq!(mine[2].status, Status::Stopped);
        let rows = summary(&mine);
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].count, rows[2].count, rows[2].stopped), (1, 0, 1));
        assert!(rows[0].per_mpx.unwrap() >= 2.0);
        assert!(summary_text(&rows).contains("elsewhere"));
    }

    #[test]
    fn a_lapse_is_a_job_of_its_own() {
        lapse("test-lapse", "shown", Some(2), Duration::from_millis(30));
        let r = recent().into_iter().rfind(|r| r.kind == "test-lapse").unwrap();
        assert_eq!((r.stage.as_str(), r.frame, r.status), ("shown", Some(2), Status::Done));
        assert!((r.ms - 30.0).abs() < 1e-6 && r.job > 0, "{r:?}");
    }

    #[test]
    fn records_are_described_for_a_person() {
        let r = Record { unix: 1.0, job: 7, kind: "view".into(), frame: Some(2), stage: "grain".into(), ms: 12.25, pixels: 2_500_000, status: Status::Stopped, engine: "gpu".into() };
        assert_eq!(r.describe(), "view #7 frame 3 grain 12.2 ms (2.5 Mpx) stopped on gpu");
        let plain = Record { kind: String::new(), frame: None, pixels: 0, status: Status::Done, engine: "cpu".into(), ..r };
        assert_eq!(plain.describe(), "grain 12.2 ms");
        assert!(session_header("2026:12:21 10:00:00", None).contains(&format!("\"simd\":\"{}\"", plenka_filmscan::simd::level())));
        assert!(default_dir().is_ok_and(|d| d.ends_with("perf")));
    }

    #[test]
    fn records_go_to_the_folder_asked() {
        let d = crate::testutil::tmp_dir("perf-write-to");
        write_to(Some(&d));
        assert_eq!(writing().as_deref(), Some(d.as_ref()));
        within(None, || drop(stage("written", 0)));
        write_to(None);
        assert_eq!(writing(), None);
        let (records, sessions) = read(std::slice::from_ref(&d.to_path_buf())).unwrap();
        assert!(records.iter().any(|r| r.stage == "written"), "{records:?}");
        assert_eq!(sessions.len(), 1);
    }

    #[test]
    fn statistics_files_have_a_header_and_old_ones_go() {
        let d = crate::testutil::tmp_dir("perf-files");
        std::fs::write(d.join("old.jsonl"), "").unwrap();
        let old = std::fs::File::options().write(true).open(d.join("old.jsonl")).unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(20 * 86400)).unwrap();
        prune(&d, KEEP_DAYS);
        assert!(!d.join("old.jsonl").exists());
        let mut w = Writer { dir: d.to_path_buf(), day: String::new(), file: None };
        let r = Record { unix: 1.0, job: 1, kind: "k".into(), frame: None, stage: "s".into(), ms: 1.0, pixels: 0, status: Status::Done, engine: "cpu".into() };
        w.append(&r, None);
        w.append(&r, None);
        let (records, sessions) = read(std::slice::from_ref(&d.to_path_buf())).unwrap();
        assert_eq!((records.len(), sessions.len()), (2, 1));
    }

    #[test]
    fn what_is_not_a_record_is_left_out() {
        // Every character a name may hold comes back.
        let r = Record { unix: 1.0, job: 2, kind: "a\\b\n\t\"c\"".into(), frame: None, stage: "s".into(), ms: 1.0, pixels: 0, status: Status::Failed, engine: "cpu".into() };
        assert_eq!(Record::parse(&r.json()), Some(r.clone()));
        assert!(r.describe().ends_with("s 1.0 ms failed"), "{}", r.describe());
        for bad in ["{\"a\" 1}", "{a: 1}", "{\"a\": 1; \"b\": 2}", "{\"a\": one}", "{\"a\": \"\\uZZZZ\"}", "{\"a\": \"open", "{\"a\": 1"] {
            assert!(parse_object(bad).is_none(), "{bad}");
        }
        assert_eq!(parse_object("{}"), Some(vec![]));
        let flags = parse_object("{\"a\": true, \"b\": false}").unwrap();
        assert_eq!(flags.iter().map(|f| &f.1).collect::<Vec<_>>(), [&Value::Number(1.0), &Value::Number(0.0)]);
        assert!(Record::parse("{\"unix\": 1, \"job\": 2, \"ms\": 3}").is_none(), "no stage");
        // Without its kind, as before there were any.
        assert_eq!(Record::parse("{\"unix\": 1, \"job\": 2, \"ms\": 3, \"stage\": \"s\"}").unwrap().kind, "");
        let d = crate::testutil::tmp_dir("perf-odd");
        let f = d.join("one.jsonl");
        std::fs::write(&f, format!("{}\ncut sho\n", r.json())).unwrap();
        // A file named itself.
        let (records, sessions) = read(&[f]).unwrap();
        assert_eq!((records, sessions.len()), (vec![r], 0));
        assert!(read(&[d.join("none.jsonl")]).unwrap_err().to_string().contains("none.jsonl"));
    }
}
