//! Solves a built-in game family from the command line.
//!
//! ```text
//! cargo run --release --example solve -- rect 5 7
//! ZERO=1 cargo run --release --example solve -- rect 7 7   # only: is it zero?
//! THREADS=1 cargo run --release --example solve -- triangle 6
//! PARALLEL_DEPTH=6 cargo run --release --example solve -- rect 5 6
//! ```

use std::time::Instant;

use taking_game::{Builder, Evaluator};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<usize> = args
        .iter()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let builder = match (args.first().map(String::as_str), numbers.as_slice()) {
        (Some("heap"), &[n]) => Builder::heap(n),
        (Some("kayles"), &[n]) => Builder::kayles(n),
        (Some("rect"), &[rows, cols]) => Builder::rect(rows, cols),
        (Some("cuboid"), lengths) if !lengths.is_empty() => Builder::hyper_cuboid(lengths),
        (Some("triangle"), &[side]) => Builder::triangle(side),
        (Some("complete"), &[n]) => Builder::complete_graph(n),
        _ => {
            eprintln!(
                "usage: solve (heap N | kayles N | rect R C | cuboid A B .. | triangle S | complete N)"
            );
            std::process::exit(2);
        }
    };
    let mut evaluator = match std::env::var("THREADS") {
        Ok(threads) => Evaluator::with_threads(threads.parse().expect("THREADS is a number")),
        Err(_) => Evaluator::new(),
    };
    if let Ok(depth) = std::env::var("PARALLEL_DEPTH") {
        evaluator.set_parallel_depth(depth.parse().expect("PARALLEL_DEPTH is a number"));
    }
    let parts = builder.build().parts();
    let start = Instant::now();
    let answer = if std::env::var_os("ZERO").is_some_and(|zero| !zero.is_empty()) {
        if evaluator.has_nimber(&parts, 0) {
            "nimber 0".to_string()
        } else {
            "nimber not 0".to_string()
        }
    } else {
        format!("nimber {}", evaluator.nimber(&parts))
    };
    let stats = evaluator.stats();
    println!(
        "{answer} in {:.3}s on {} threads ({} cached, {} searched, {} expanded, {} duplicated, {} by symmetry)",
        start.elapsed().as_secs_f64(),
        evaluator.threads(),
        stats.cached,
        stats.searched,
        stats.expanded,
        stats.duplicated,
        stats.symmetric,
    );
}
