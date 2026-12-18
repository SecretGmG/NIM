//! A board as a short text, for links (`play.html#1.…`) and local storage.
//!
//! Version 1, the format the play page has used since it went online:
//! `"1."` followed by base64url (no padding) of unsigned LEB128 varints:
//! the dot count; per dot the change in x and in y from the previous dot,
//! in tenths of a unit, zigzag-encoded so that small negative steps stay
//! small; the line count; per line its length and its dot indices in
//! increasing order, each as the gap from the previous one.
//!
//! A unit is the distance between neighbouring dots of a preset
//! ([`SPACING`] world units), and y points down, as on the screen. A 10×10
//! rectangle takes about 560 characters.

use crate::geom::Vec2;
use crate::model::Board;
use crate::presets::SPACING;

const VERSION: &str = "1";
/// The most dots a link may hold; far more than anyone draws by hand.
const MAX_DOTS: u32 = 4096;
const DAMAGED: &str = "This link holds a damaged board.";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn encode(board: &Board) -> String {
    let mut bytes = Vec::new();
    let mut put = |mut n: u32| {
        loop {
            let byte = (n & 0x7f) as u8;
            n >>= 7;
            if n == 0 {
                bytes.push(byte);
                break;
            }
            bytes.push(byte | 0x80);
        }
    };
    let zigzag = |n: i32| ((n << 1) ^ (n >> 31)) as u32;
    put(board.nodes().len() as u32);
    let (mut px, mut py) = (0, 0);
    for node in board.nodes() {
        let x = (node.pos.x / SPACING * 10.0).round() as i32;
        let y = (-node.pos.y / SPACING * 10.0).round() as i32;
        put(zigzag(x.wrapping_sub(px)));
        put(zigzag(y.wrapping_sub(py)));
        (px, py) = (x, y);
    }
    let index = |id| {
        board
            .nodes()
            .iter()
            .position(|node| node.id == id)
            .expect("lines refer to dots on the board") as u32
    };
    put(board.lines().len() as u32);
    for line in board.lines() {
        let mut indices: Vec<u32> = line.nodes().iter().map(|&id| index(id)).collect();
        indices.sort_unstable();
        put(indices.len() as u32);
        let mut previous: i64 = -1;
        for i in indices {
            put((i as i64 - previous - 1) as u32);
            previous = i as i64;
        }
    }
    format!("{VERSION}.{}", to_base64url(&bytes))
}

/// The board in `text`, or a sentence saying what is wrong with it.
pub fn decode(text: &str) -> Result<Board, String> {
    let (version, data) = text.split_once('.').unwrap_or((text, ""));
    if version != VERSION || !text.contains('.') {
        return Err("This link holds a board in a format this page does not know.".into());
    }
    let bytes = from_base64url(data).ok_or(DAMAGED)?;
    let mut at = 0;
    let mut get = || -> Result<u32, String> {
        let (mut n, mut shift) = (0u32, 0u32);
        loop {
            if at >= bytes.len() || shift > 28 {
                return Err(DAMAGED.into());
            }
            let byte = bytes[at];
            at += 1;
            n |= ((byte & 0x7f) as u32).wrapping_shl(shift);
            shift += 7;
            if byte & 0x80 == 0 {
                return Ok(n);
            }
        }
    };
    let unzigzag = |n: u32| ((n >> 1) as i32) ^ -((n & 1) as i32);
    let count = get()?;
    if count > MAX_DOTS {
        return Err(format!("This link holds more than {MAX_DOTS} dots."));
    }
    let mut board = Board::default();
    let mut ids = Vec::with_capacity(count as usize);
    let (mut x, mut y) = (0i32, 0i32);
    for _ in 0..count {
        x = x.wrapping_add(unzigzag(get()?));
        y = y.wrapping_add(unzigzag(get()?));
        let pos = Vec2::new(x as f32, -(y as f32)) * (SPACING / 10.0);
        ids.push(board.add_node(pos));
    }
    let lines = get()?;
    for _ in 0..lines {
        let length = get()?;
        if length > count {
            return Err(DAMAGED.into());
        }
        let mut line = Vec::with_capacity(length as usize);
        let mut previous: i64 = -1;
        for _ in 0..length {
            previous += get()? as i64 + 1;
            if previous >= count as i64 {
                return Err(DAMAGED.into());
            }
            line.push(ids[previous as usize]);
        }
        // Lines with fewer than two dots or seen before are skipped, as
        // the page always did.
        let _ = board.add_line(line);
    }
    if at != bytes.len() {
        return Err(DAMAGED.into());
    }
    Ok(board)
}

fn to_base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        let chars = (chunk.len() * 8).div_ceil(6);
        for k in 0..chars {
            out.push(ALPHABET[(n >> (18 - 6 * k) & 63) as usize] as char);
        }
    }
    out
}

fn from_base64url(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut value) = (0u32, 0u32);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|&a| a == c)? as u32;
        value = ((value << 6) | v) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((value >> bits & 0xff) as u8);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::Preset;

    /// The board as (x, y) in link units and lines as dot indices.
    fn plain(board: &Board) -> (Vec<(f32, f32)>, Vec<Vec<usize>>) {
        let file = board.to_file();
        let dots = file
            .nodes
            .iter()
            .map(|&[x, y]| (x / SPACING, -y / SPACING))
            .collect();
        (dots, file.lines)
    }

    fn close(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(p, q)| (p.0 - q.0).abs() < 1e-4 && (p.1 - q.1).abs() < 1e-4)
    }

    #[test]
    fn links_made_by_the_javascript_page_still_open() {
        // Made by blog/js/play/codec.js before it was replaced by this module.
        let board = decode("1.BQAAFAAUAB0aIU8DAwAAAAICAAMAAgA").unwrap();
        let (dots, lines) = plain(&board);
        let expected = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.5, 1.3), (-1.2, -2.7)];
        assert!(close(&dots, &expected), "{dots:?}");
        assert_eq!(lines, vec![vec![0, 1, 2], vec![2, 3], vec![0, 3, 4]]);

        assert!(decode("1.AAA").unwrap().is_empty());

        let one = decode("1.AdIPAQA").unwrap();
        assert!(close(&plain(&one).0, &[(100.1, -0.1)]));

        // A 3×4 rectangle as the page drew it, rows of four.
        let rect = decode(
            "1.DB0TABQAFBQnABQAFBQnABQAFBQnABQAFAcEAAICAgQBAgICBAICAgIDAAAAAwMAAAMGAAADCQAA",
        )
        .unwrap();
        let (dots, lines) = plain(&rect);
        assert_eq!(dots.len(), 12);
        assert_eq!(
            lines,
            vec![
                vec![0, 3, 6, 9],
                vec![1, 4, 7, 10],
                vec![2, 5, 8, 11],
                vec![0, 1, 2],
                vec![3, 4, 5],
                vec![6, 7, 8],
                vec![9, 10, 11]
            ]
        );
        assert_eq!(
            rect.indexed(|_| true).unwrap().position,
            Preset::Rect(3, 4)
                .board()
                .indexed(|_| true)
                .unwrap()
                .position
        );
        // Encoding gives the same text back.
        for link in [
            "1.BQAAFAAUAB0aIU8DAwAAAAICAAMAAgA",
            "1.AAA",
            "1.AdIPAQA",
            "1.DB0TABQAFBQnABQAFBQnABQAFBQnABQAFAcEAAICAgQBAgICBAICAgIDAAAAAwMAAAMGAAADCQAA",
        ] {
            assert_eq!(encode(&decode(link).unwrap()), link);
        }
    }

    #[test]
    fn boards_round_trip_and_links_stay_short() {
        for preset in Preset::all().into_iter().chain([Preset::Rect(10, 10)]) {
            let board = preset.board();
            let link = encode(&board);
            assert!(link.starts_with("1."));
            assert!(link[2..].bytes().all(|b| ALPHABET.contains(&b)));
            let back = decode(&link).unwrap();
            let (a, b) = (plain(&board), plain(&back));
            // Positions are kept to a tenth of a unit.
            assert!(
                a.0.iter()
                    .zip(&b.0)
                    .all(|(p, q)| (p.0 - q.0).abs() <= 0.051 && (p.1 - q.1).abs() <= 0.051)
            );
            assert_eq!(a.1, b.1, "{preset:?}");
        }
        assert!(encode(&Preset::Rect(10, 10).board()).len() < 600);
    }

    #[test]
    fn broken_links_say_what_is_wrong() {
        assert!(decode("9.AAAA").unwrap_err().contains("format"));
        assert!(decode("hello").unwrap_err().contains("format"));
        assert!(decode("1.%%%").unwrap_err().contains("damaged"));
        assert!(decode("1.Bw").unwrap_err().contains("damaged"));
        // Trailing bytes, or a line through a dot that is not there.
        assert!(decode("1.AAAA").unwrap_err().contains("damaged"));
        assert!(decode("1.AQAAAQIABQ").unwrap_err().contains("damaged"));
    }
}
