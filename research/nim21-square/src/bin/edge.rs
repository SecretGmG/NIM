//! Bounded-memory P/N for seven rows and nine columns.
//! See EDGE.md for run limits, file format and recovery.
// Terminal cancellation may close the pipes before the checkpoint finishes.
// A failed log write must not unwind the search or the save.
macro_rules! progress {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}
macro_rules! answer {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

#[path = "edge/checkpoint.rs"]
mod checkpoint;
#[path = "edge/slot.rs"]
mod slot;
#[path = "edge/spill.rs"]
mod spill;
use checkpoint::Checkpoint;
use rayon::prelude::*;
use slot::Slot;
use spill::Spill;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, atomic::AtomicU32};
use std::time::Instant;
use std::{
    io,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
    time::Duration,
};
type Board = [u16; 7];

const fn choose() -> [[u64; 128]; 9] {
    let mut a = [[0; 128]; 9];
    let mut i = 0;
    while i < 9 {
        let mut v = 0;
        while v < 128 {
            // C(v+i, i+1)
            let mut x = 1u64;
            let mut j = 0;
            while j <= i {
                x = x * (v + j) as u64 / (j + 1) as u64;
                j += 1;
            }
            a[i][v] = x;
            v += 1;
        }
        i += 1;
    }
    a
}

#[inline(always)]
fn spread(row: u16) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
    {
        unsafe { std::arch::x86_64::_pdep_u64(row as u64, 0x0102040810204081) }
    }
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    {
        (0..9).fold(0, |a, i| a | (((row as u64 >> i) & 1) << (i * 7)))
    }
}

#[inline]
fn key(mut b: Board) -> (u64, Board) {
    // Group by degree and histogram of intersections with other rows.
    // Ties may cost memo hits but the key retains the full matrix.
    let mut a = b.map(|r| ((r.count_ones() as u64) << 40) | r as u64);
    for i in 0..7 {
        for j in 0..i {
            let x = 1u64 << (9 + 3 * (b[i] & b[j]).count_ones());
            a[i] += x;
            a[j] += x;
        }
    }
    a.sort_unstable();
    let mut packed = 0;
    for i in 0..7 {
        b[i] = (a[i] & 511) as u16;
        packed |= spread(b[i]) << i;
    }
    let mut cols: [u8; 9] = std::array::from_fn(|i| ((packed >> (i * 7)) & 127) as u8);
    cols.sort_unstable();
    static C: [[u64; 128]; 9] = choose();
    let mut rank = 0;
    for i in 0..9 {
        rank += C[i][cols[i] as usize];
    }
    (rank, b)
}

fn children(b: Board, mut f: impl FnMut(Board) -> bool) -> bool {
    let mut cols = [0u8; 9];
    for (i, r) in b.iter().enumerate() {
        for (j, c) in cols.iter_mut().enumerate() {
            *c |= (((r >> j) & 1) as u8) << i;
        }
    }
    let mut prev = [0u16; 9];
    for i in 1..9 {
        if let Some(j) = cols[..i].iter().rposition(|&c| c == cols[i]) {
            prev[i] = 1 << j;
        }
    }
    for i in (0..7).rev() {
        let r = b[i];
        if r == 0 || b[i + 1..].contains(&r) {
            continue;
        }
        let mut sub = r;
        while sub != 0 {
            let mut todo = sub;
            while todo != 0 {
                if prev[todo.trailing_zeros() as usize] & !sub != 0 {
                    break;
                }
                todo &= todo - 1;
            }
            if todo == 0 {
                let mut c = b;
                c[i] ^= sub;
                if f(c) {
                    return true;
                }
            }
            sub = (sub - 1) & r;
        }
    }
    for j in 0..9 {
        let col = cols[j];
        if prev[j] != 0 || col.count_ones() < 2 {
            continue;
        }
        let mut sub = col;
        while sub != 0 {
            if sub.count_ones() > 1 {
                let mut c = b;
                let mut t = sub;
                while t != 0 {
                    c[t.trailing_zeros() as usize] ^= 1 << j;
                    t &= t - 1;
                }
                if f(c) {
                    return true;
                }
            }
            sub = (sub - 1) & col;
        }
    }
    false
}

const LEGACY_MIB: usize = 12288;
struct Cache<S: Slot> {
    slots: Vec<S>,
    spill: Option<Mutex<Spill>>,
    protect: bool,
    cost: u64,
    nodes: AtomicU64,
    replaced: AtomicU64,
    started: Instant,
    stop: Arc<AtomicBool>,
}
impl<S: Slot> Cache<S> {
    fn new(stop: Arc<AtomicBool>, run: &Run) -> io::Result<Self> {
        let count = (run.mib << 20) / S::WIDTH;
        let mut slots = Vec::new();
        slots.try_reserve_exact(count).map_err(io::Error::other)?;
        slots.resize_with(count, S::default);
        Ok(Self {
            slots,
            spill: run
                .spill
                .map(|mib| {
                    Spill::new(
                        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".local"),
                        mib,
                    )
                })
                .transpose()?,
            protect: run.protect,
            cost: run.cost,
            nodes: AtomicU64::new(0),
            replaced: AtomicU64::new(0),
            started: Instant::now(),
            stop,
        })
    }
    // Once stop is set it is never cleared. An interrupted search cannot
    // publish a result or back up a guessed value to a parent.
    fn solve(&self, board: Board, depth: usize) -> Option<bool> {
        if self.stop.load(Relaxed) {
            return None;
        }
        let (k, b) = key(board);
        if k == 0 {
            return Some(false);
        }
        let hash = k.wrapping_mul(0x9e3779b97f4a7c15) & ((1 << 45) - 1);
        let (index, tag) = S::address(hash, self.slots.len() / S::WAYS);
        let bucket = &self.slots[index * S::WAYS..][..S::WAYS];
        let mut slot = S::WAYS;
        for (j, x) in bucket.iter().enumerate() {
            let value = x.read();
            if value == 0 {
                slot = j;
                break;
            }
            if value & (S::WIN - 1) == tag {
                return Some(value & S::WIN != 0);
            }
        }
        if slot == S::WAYS
            && let Some(spill) = &self.spill
            && let Some(win) = spill.lock().unwrap().access(k, None)
        {
            return Some(win);
        }
        // Approximate expansion cost in parallel. It only influences retention.
        let before = self.nodes.load(Relaxed);
        let w = if depth > 0 {
            self.parallel(b, depth)
        } else {
            let mut interrupted = false;
            let found = children(b, |c| match self.solve(c, 0) {
                Some(win) => !win,
                None => {
                    interrupted = true;
                    true
                }
            });
            if interrupted {
                return None;
            }
            found
        };
        if self.stop.load(Relaxed) {
            return None;
        }
        let v = tag | if w { S::WIN } else { 0 };
        if v != 0 {
            // Check again after searching, since other positions may have
            // filled this bucket meanwhile.
            for x in &bucket[slot..] {
                let old = x.read();
                if old == 0 || old & (S::WIN - 1) == tag {
                    x.write(v);
                    slot = 0;
                    break;
                }
                slot = S::WAYS;
            }
            if slot == S::WAYS {
                let ticket = self.replaced.fetch_add(1, Relaxed) as usize;
                let costly = self.nodes.load(Relaxed).saturating_sub(before) >= self.cost;
                if costly && let Some(spill) = &self.spill {
                    spill.lock().unwrap().access(k, Some(w));
                }
                let pos = if self.protect {
                    if costly {
                        S::WAYS - 1
                    } else {
                        ticket % (S::WAYS - 1)
                    }
                } else {
                    ticket % S::WAYS
                };
                bucket[pos].write(v);
            }
        }
        let n = self.nodes.fetch_add(1, Relaxed);
        if n > 0 && n.is_multiple_of(50_000_000) {
            self.status();
        }
        Some(w)
    }
    fn status(&self) {
        progress!(
            "{:.4}s {} evaluations {} evictions",
            self.started.elapsed().as_secs_f64(),
            self.nodes.load(Relaxed),
            self.replaced.load(Relaxed)
        );
    }
    fn parallel(&self, b: Board, depth: usize) -> bool {
        let mut c = vec![];
        children(b, |x| {
            c.push((key(x).0, x));
            false
        });
        c.sort_unstable_by_key(|p| p.0);
        c.dedup_by_key(|p| p.0);
        c.sort_by_key(|p| p.1.iter().map(|r| r.count_ones()).sum::<u32>());
        // A missing result implies the stop flag is set. Recheck it in
        // solve before caching. Acquire/release synchronization comes from
        // the Rayon join.
        c.into_par_iter()
            .any(|(_, x)| self.solve(x, depth - 1) != Some(true))
    }
}
fn survey(cache: &Cache<impl Slot>, label: &str) {
    for (h, w) in [(5, 7), (5, 9), (6, 7), (7, 7), (6, 9), (7, 8), (7, 9)] {
        let row = (1 << w) - 1;
        let full = std::array::from_fn(|i| if i < h { row } else { 0 });
        for axis in 0..2 {
            let max = if axis == 0 { w } else { h };
            for s in 0..max {
                let mut b = full;
                if axis == 0 {
                    b[0] = (1 << s) - 1;
                } else {
                    for r in &mut b[..h - s] {
                        *r ^= 1;
                    }
                }
                progress!("start {h}x{w} axis={axis} left={s}");
                let Some(win) = cache.solve(b, 2) else {
                    return;
                };
                let p = !win;
                answer!(
                    "{label}{h}x{w} {} left {s} {}",
                    if axis == 0 { "row" } else { "column" },
                    if p { "P" } else { "N" }
                );
                cache.status();
                if p {
                    break;
                }
            }
        }
    }
}

#[derive(Default)]
struct Run {
    mib: usize,
    protect: bool,
    cost: u64,
    spill: Option<u64>,
    path: Option<PathBuf>,
    prefix: Option<PathBuf>,
    seconds: Option<Duration>,
    board: Option<Board>,
}
impl Run {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut disposable = false;
        let mut run = Self {
            mib: 512,
            cost: 4,
            ..Self::default()
        };
        while let Some(flag) = args.next() {
            if flag == "--no-cache" {
                disposable = true;
                continue;
            }
            let value = args.next().ok_or("expected a value after the option")?;
            match flag.as_str() {
                "--cache-mib" => run.mib = value.parse().map_err(|_| "invalid cache size")?,
                "--spill-mib" => run.spill = Some(value.parse().map_err(|_| "invalid spill size")?),
                "--cost" => run.cost = value.parse().map_err(|_| "invalid cost")?,
                "--policy" => {
                    run.protect = match value.as_str() {
                        "replace" => false,
                        "protect" => true,
                        _ => return Err("expected replace or protect".into()),
                    }
                }
                "--cache" => run.path = Some(value.into()),
                "--recover-prefix" => run.prefix = Some(value.into()),
                "--seconds" => {
                    run.seconds = Some(Duration::from_secs(
                        value.parse().map_err(|_| "invalid time limit")?,
                    ))
                }
                "--board" => {
                    let mut board = [0; 7];
                    for (i, r) in value.split(',').enumerate() {
                        let v: u16 = r.parse().map_err(|_| "expected decimal row masks")?;
                        if i >= 7 || v > 511 {
                            return Err("board exceeds 7 by 9".into());
                        }
                        board[i] = v;
                    }
                    run.board = Some(board);
                }
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        if !(1..=LEGACY_MIB).contains(&run.mib)
            || run.spill.is_some_and(|m| !(1..=65536).contains(&m))
        {
            return Err("cache must be 1..12288 MiB and spill 1..65536 MiB".into());
        }
        if run.prefix.is_some() && run.mib != LEGACY_MIB {
            return Err("raw recovery requires --cache-mib 12288".into());
        }
        if run.prefix.is_some() && run.path.is_none() {
            return Err("recovery requires a new --cache FILE".into());
        }
        if disposable && run.path.is_some() {
            return Err("--no-cache conflicts with --cache".into());
        }
        if !disposable && run.path.is_none() {
            let name = if run.mib == LEGACY_MIB {
                "clean.cache".to_owned()
            } else {
                format!("clean-{}.cache", run.mib)
            };
            run.path = Some(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join(".local")
                    .join(name),
            );
        }
        Ok(run)
    }
}

// Report errors as plain messages. Every failure, including a stopped
// search, exits with status 1.
fn main() {
    if let Err(e) = start() {
        progress!("Error: {e}");
        std::process::exit(1);
    }
}

fn start() -> Result<(), Box<dyn std::error::Error>> {
    let run = Run::parse(std::env::args().skip(1))?;
    // Keep worker stacks and per-worker search buffers bounded too.
    let threads = std::env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 4);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()?;
    if run.mib == LEGACY_MIB {
        execute::<AtomicU16>(run)
    } else {
        execute::<AtomicU32>(run)
    }
}

fn execute<S: Slot>(run: Run) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = &run.path {
        progress!("checkpoint {} (Ctrl-C to stop and save)", path.display());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
    } else {
        progress!("checkpointing disabled");
    }
    let file = run.path.clone().map(Checkpoint::open).transpose()?;
    let stop = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&stop);
    ctrlc::set_handler(move || {
        signal.store(true, Relaxed);
        progress!("stop requested, waiting for shutdown");
    })?;
    let mut cache = Cache::<S>::new(stop, &run)?;
    let mut recovered = false;
    let mut imported = false;
    if let Some(cp) = &file {
        match (cp.load(&mut cache.slots)?, run.prefix) {
            (Some(_), Some(_)) => return Err("recovery needs a new checkpoint path".into()),
            (Some(flag), None) => recovered = flag,
            (None, Some(path)) => {
                checkpoint::recover(&path, &mut cache.slots)?;
                recovered = true;
                imported = true;
            }
            (None, None) => {}
        }
    }
    let label = if recovered {
        "PROVISIONAL (raw prefix) "
    } else {
        ""
    };
    progress!(
        "{label}{} threads, {} MiB cache",
        rayon::current_num_threads(),
        run.mib
    );
    cache.started = Instant::now();
    std::thread::scope(|scope| -> io::Result<()> {
        let (done, rx) = mpsc::channel::<()>();
        let worker = scope.spawn(|| {
            if let Some(board) = run.board {
                if let Some(win) = cache.solve(board, 2) {
                    answer!("{label}{board:?} {}", if win { "N" } else { "P" });
                }
            } else {
                survey(&cache, label);
            }
            drop(done);
        });
        let mut saved = 0;
        let mut last_save = Instant::now();
        let mut last_status = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {
                    if run.seconds.is_some_and(|d| cache.started.elapsed() >= d) {
                        cache.stop.store(true, Relaxed);
                    }
                    if cache.stop.load(Relaxed) {
                        break;
                    }
                    if last_status.elapsed() >= Duration::from_secs(60) {
                        cache.status();
                        last_status = Instant::now();
                    }
                    if let Some(cp) = &file
                        && last_save.elapsed() >= Duration::from_secs(900)
                    {
                        saved = cache.nodes.load(Relaxed);
                        if let Err(e) = cp.save(&cache.slots, recovered) {
                            cache.stop.store(true, Relaxed);
                            return Err(e);
                        }
                        imported = false;
                        last_save = Instant::now();
                    }
                }
            }
        }
        worker.join().expect("search thread failed");
        if let Some(spill) = &cache.spill {
            spill.lock().unwrap().report();
        }
        cache.status();
        if let Some(cp) = &file
            && (imported || cache.nodes.load(Relaxed) != saved)
        {
            cp.save(&cache.slots, recovered)?;
        }
        Ok(())
    })?;
    if cache.stop.load(Relaxed) {
        if let Some(path) = run.path.filter(|p| p.is_file()) {
            progress!(
                "checkpoint ready at {}. Rerun the same query to resume.",
                path.display()
            );
        }
        return Err("search stopped before completion".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[test]
    fn persistent_by_default() {
        let parse = |args: &[&str]| Run::parse(args.iter().map(|s| s.to_string()));
        assert!(
            parse(&[])
                .unwrap()
                .path
                .unwrap()
                .ends_with(".local/clean-512.cache")
        );
        assert!(parse(&["--no-cache"]).unwrap().path.is_none());
        assert!(parse(&["--cache", "x", "--no-cache"]).is_err());
        assert!(parse(&["--recover-prefix", "x"]).is_err());
        for flag in ["--cache-mib", "--spill-mib"] {
            assert!(parse(&[flag, "0"]).is_err());
            assert!(parse(&[flag, "999999"]).is_err());
        }
        assert!(
            parse(&["--cache-mib", "12288"])
                .unwrap()
                .path
                .unwrap()
                .ends_with(".local/clean.cache")
        );
        assert!(
            parse(&[
                "--cache-mib",
                "1",
                "--cache",
                "fresh",
                "--recover-prefix",
                "x"
            ])
            .is_err()
        );
    }

    #[test]
    fn agreement_with_direct_mex() {
        let mut seen: HashMap<u64, bool> = HashMap::new();
        for (mask, g) in nim21_square::labelled_nimbers(4, 4).into_iter().enumerate() {
            let board = std::array::from_fn(|i| {
                if i < 4 {
                    ((mask >> (4 * i)) & 15) as u16
                } else {
                    0
                }
            });
            let (id, sorted) = key(board);
            let win = children(sorted, |child| !seen[&key(child).0]);
            assert_eq!(win, g != 0, "board {mask:x}");
            if let Some(previous) = seen.insert(id, win) {
                assert_eq!(previous, win);
            }
        }
    }

    #[test]
    fn bounded_table_matches_labelled_games() {
        let run = Run {
            mib: 1,
            ..Run::default()
        };
        let cache = Cache::<AtomicU32>::new(Arc::new(AtomicBool::new(false)), &run).unwrap();
        assert_eq!(cache.slots.len(), 1 << 18);
        for (mask, g) in nim21_square::labelled_nimbers(4, 4).into_iter().enumerate() {
            let mut b = [0; 7];
            for (i, row) in b[..4].iter_mut().enumerate() {
                *row = ((mask >> (i * 4)) & 15) as u16;
            }
            assert_eq!(cache.solve(b, 0), Some(g != 0));
        }
    }

    #[test]
    fn all_nine_columns() {
        for r in 0..512 {
            let expected = (0..9).fold(0u64, |a, i| a | (((r as u64 >> i) & 1) << (i * 7)));
            assert_eq!(spread(r), expected);
        }
        assert_eq!(key([511; 7]).0, 33_469_894_423_679);
        assert_eq!(key([0; 7]).0, 0);
    }

    #[test]
    fn cancelled_query_never_produces_an_answer() {
        let stopped = Cache::<AtomicU32> {
            spill: None,
            protect: false,
            cost: 4,
            slots: Vec::new(),
            started: Instant::now(),
            nodes: AtomicU64::new(0),
            replaced: AtomicU64::new(0),
            stop: Arc::new(AtomicBool::new(true)),
        };
        assert_eq!(stopped.solve([511; 7], 2), None);
        assert_eq!(stopped.nodes.load(Relaxed), 0);
    }
}
