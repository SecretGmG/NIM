//! Read the original NLCACH01 result as historical data. This is *not* a solver.
use nim21_square::report_openings;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufReader, Read},
};
const N: usize = 7;
const ROW: u8 = 127;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
enum Shape {
    Parallel(u32, u32, u32), // smaller/larger hole count, intersection
    Cross(u32, u32, bool),   // arm lengths excluding the intersection, corner absent?
}

// Canonical description of the holes whenever two lines cover them.
fn shape(board: u64) -> Option<Shape> {
    let rows: [u8; N] = std::array::from_fn(|r| !((board >> (N * r)) as u8) & ROW);
    let cols: [u8; N] =
        std::array::from_fn(|c| (0..N).fold(0, |s, r| s | ((rows[r] >> c) & 1) << r));
    let mut best = None;
    let mut consider = |s| best = Some(best.map_or(s, |old: Shape| old.min(s)));
    for lines in [rows, cols] {
        let mut nonempty = lines.into_iter().filter(|&l| l != 0);
        let a = nonempty.next().unwrap_or(0);
        let b = nonempty.next().unwrap_or(0);
        if nonempty.next().is_none() {
            let (p, q) = (a.count_ones(), b.count_ones());
            consider(Shape::Parallel(p.min(q), p.max(q), (a & b).count_ones()));
        }
    }
    for (r, &row) in rows.iter().enumerate() {
        for (c, &col) in cols.iter().enumerate() {
            if rows
                .iter()
                .enumerate()
                .all(|(i, &line)| i == r || line & !(1 << c) == 0)
            {
                let corner = (row >> c) & 1;
                let p = row.count_ones() - u32::from(corner);
                let q = col.count_ones() - u32::from(corner);
                consider(Shape::Cross(p.min(q), p.max(q), corner != 0));
            }
        }
    }
    best
}
fn word(reader: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}
fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .expect("pass a 7x7 NLCACH01 file");
    let mut f = BufReader::new(File::open(path)?);
    let mut magic = [0; 8];
    f.read_exact(&mut magic)?;
    assert_eq!(&magic, b"NLCACH01");
    let entries = word(&mut f)?;
    let mut values = HashMap::new();
    for _ in 0..entries {
        let g = word(&mut f)? as usize;
        let components = word(&mut f)?;
        let (mut used_r, mut used_c) = (0, 0);
        let mut board = 0u64;
        for _ in 0..components {
            let rows = word(&mut f)? as usize;
            let cols = word(&mut f)? as usize;
            assert_eq!(word(&mut f)? as usize, rows);
            assert!(rows <= N && cols <= N);
            for r in 0..rows {
                let bits = word(&mut f)?;
                assert!(bits < 1 << cols);
                if used_r + rows <= N && used_c + cols <= N {
                    board |= bits << ((used_r + r) * N + used_c);
                }
            }
            used_r += rows;
            used_c += cols;
        }
        if used_r <= N
            && used_c <= N
            && board.count_ones() >= 35
            && let Some(key) = shape(board)
            && let Some(old) = values.insert(key, g)
        {
            assert_eq!(old, g, "conflicting stored values for {key:?}");
        }
    }
    assert_eq!(f.read(&mut [0])?, 0);
    println!("{entries} historical cache entries read");
    report_openings(N, N, |b| values[&shape(b).unwrap()]);
    Ok(())
}
