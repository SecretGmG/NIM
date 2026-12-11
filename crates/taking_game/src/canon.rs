//! Move generation and canonical forms.
//!
//! Canonicalisation is deliberately incomplete: isomorphic positions usually,
//! but not always, get the same [`Part`]. Every step is an exact relabelling,
//! so an imperfect canonical form only costs cache hits, never correctness.

use crate::{Nodes, Part, first_nodes, nodes_iter, position::reduce};

/// Representative moves of reduced `lines` covering `nodes`.
pub(crate) fn moves(nodes: Nodes, lines: &[Nodes]) -> Vec<Nodes> {
    let classes = twin_classes(nodes, lines);
    let mut takes = Vec::new();
    for &line in lines {
        line_moves(line, &classes, &mut takes);
    }
    takes.sort_unstable();
    takes.dedup();
    takes
}

/// Partitions `nodes` into classes of nodes lying on exactly the same lines.
fn twin_classes(nodes: Nodes, lines: &[Nodes]) -> Vec<Nodes> {
    let mut classes = vec![nodes];
    for &line in lines {
        for i in 0..classes.len() {
            let (inside, outside) = (classes[i] & line, classes[i] & !line);
            if inside != 0 && outside != 0 {
                classes[i] = inside;
                classes.push(outside);
            }
        }
    }
    classes
}

/// Pushes every nonempty move on `line` that takes the lowest few nodes of
/// each twin class on it.
fn line_moves(line: Nodes, classes: &[Nodes], takes: &mut Vec<Nodes>) {
    let classes: Vec<Nodes> = classes.iter().copied().filter(|c| c & line != 0).collect();
    // An odometer over how many nodes are taken from each class.
    let mut taken = vec![0 as Nodes; classes.len()];
    loop {
        let Some(digit) = (0..classes.len()).find(|&i| taken[i] != classes[i]) else {
            return;
        };
        let rest = classes[digit] & !taken[digit];
        taken[digit] |= rest.isolate_lowest_one();
        taken[..digit].fill(0);
        takes.push(taken.iter().fold(0, |take, t| take | t));
    }
}

/// The canonical parts of reduced `lines`, with equal pairs cancelled.
pub(crate) fn parts(lines: &[Nodes]) -> Vec<Part> {
    let mut parts: Vec<Part> = components(lines.to_vec())
        .iter()
        .map(|component| canonical(component))
        .collect();
    impartial::cancel_pairs(&mut parts);
    parts
}

/// Splits reduced lines into connected components.
fn components(mut lines: Vec<Nodes>) -> Vec<Vec<Nodes>> {
    let mut components = Vec::new();
    while let Some(first) = lines.pop() {
        let mut nodes = first;
        let mut component = vec![first];
        loop {
            let before = component.len();
            lines.retain(|&line| {
                let touches = line & nodes != 0;
                if touches {
                    nodes |= line;
                    component.push(line);
                }
                !touches
            });
            if component.len() == before {
                break;
            }
        }
        components.push(component);
    }
    components
}

/// Rounds of tie-breaking between equally coloured nodes.
const TIE_BREAK_ROUNDS: usize = 2;

/// The canonical form of connected, reduced lines.
///
/// Nodes are ordered by their refined colour, and lines by colour and
/// relabelled contents. Ties between nodes are then broken by the positions
/// of the lines through them, which in turn depend on the node order.
fn canonical(lines: &[Nodes]) -> Part {
    let nodes = lines.iter().fold(0, |nodes, line| nodes | line);
    let n = nodes.count_ones() as usize;
    if lines.len() == 1 {
        return Part::dual(1, &vec![1; n]);
    }

    let mut edges = lines.to_vec();
    if nodes != first_nodes(n) {
        let mut index = [0u8; 128];
        for (i, node) in nodes_iter(nodes).enumerate() {
            index[node] = i as u8;
        }
        edges.iter_mut().for_each(|e| *e = relabel(*e, &index));
    }

    let (node_keys, edge_keys) = refine(n, &edges, CANONICAL_ROUNDS);
    if edges.len() > 128 {
        return primal(n, &edges, &node_keys, &edge_keys);
    }

    dual(n, &edges, (node_keys, edge_keys), INDIVIDUALISE)
}

/// Levels of individualisation for lines that colour refinement cannot tell
/// apart.
const INDIVIDUALISE: usize = 1;

/// The dual canonical form: only the order of the lines matters, as the nodes
/// are then described by the (sorted) sets of line positions through them.
///
/// Lines are ordered by colour. If colours tie, each line of the smallest tied
/// class is individualised in turn (up to `depth` levels deep), and the
/// smallest resulting form is kept. Beyond that, ties are broken by the
/// colours and line sets of the nodes on each line, which is cheap but not
/// invariant.
fn dual(n: usize, edges: &[Nodes], keys: (Vec<u64>, Vec<u64>), depth: usize) -> Part {
    let (node_keys, edge_keys) = &keys;
    let mut line_order: Vec<usize> = (0..edges.len()).collect();
    line_order.sort_by_key(|&e| edge_keys[e]);

    if depth > 0 {
        let smallest_tie = line_order
            .chunk_by(|&a, &b| edge_keys[a] == edge_keys[b])
            .filter(|class| class.len() > 1)
            .min_by_key(|class| class.len());
        if let Some(class) = smallest_tie {
            return class
                .iter()
                .map(|&e| {
                    let mut keys = keys.clone();
                    keys.1[e] = mix(keys.1[e] ^ 0x1d);
                    for _ in 0..CANONICAL_ROUNDS {
                        refine_round(&mut keys, edges);
                    }
                    dual(n, edges, keys, depth - 1)
                })
                .min()
                .expect("a tied class has two lines");
        }
    }

    let mut line_keys: Vec<(u64, u64)> = edge_keys.iter().map(|&key| (key, 0)).collect();
    let mut nodes = [0 as Nodes; 128];
    for round in 0..=TIE_BREAK_ROUNDS {
        nodes = [0; 128];
        for (position, &e) in line_order.iter().enumerate() {
            nodes_iter(edges[e]).for_each(|node| nodes[node] |= 1 << position);
        }
        let tied = line_order
            .windows(2)
            .any(|w| line_keys[w[0]] == line_keys[w[1]]);
        if round == TIE_BREAK_ROUNDS || !tied {
            break;
        }
        for (e, key) in line_keys.iter_mut().enumerate() {
            key.1 = nodes_iter(edges[e]).fold(0u64, |acc, node| {
                let set = nodes[node];
                acc.wrapping_add(mix(
                    node_keys[node] ^ mix(set as u64 ^ mix((set >> 64) as u64))
                ))
            });
        }
        // Stable, so that remaining ties keep the previous order.
        line_order.sort_by_key(|&e| line_keys[e]);
    }
    let nodes = &mut nodes[..n];
    nodes.sort_unstable();
    Part::dual(edges.len(), nodes)
}

/// The primal canonical form, ordering nodes as well as lines.
fn primal(n: usize, edges: &[Nodes], node_keys: &[u64], edge_keys: &[u64]) -> Part {
    let mut node_order: Vec<usize> = (0..n).collect();
    node_order.sort_by_key(|&i| node_keys[i]);
    let mut edge_order: Vec<usize> = (0..edges.len()).collect();
    let mut relabelled = edges.to_vec();
    for round in 0..=TIE_BREAK_ROUNDS {
        let mut index = [0u8; 128];
        for (new, &old) in node_order.iter().enumerate() {
            index[old] = new as u8;
        }
        for (r, &e) in relabelled.iter_mut().zip(edges) {
            *r = relabel(e, &index);
        }
        edge_order.sort_by_key(|&e| (edge_keys[e], relabelled[e]));
        if round == TIE_BREAK_ROUNDS || edges.len() > 128 {
            break;
        }
        let mut positions = [0u128; 128];
        for (position, &e) in edge_order.iter().enumerate() {
            nodes_iter(edges[e]).for_each(|node| positions[node] |= 1 << position);
        }
        // Stable, so that remaining ties keep the previous order.
        node_order.sort_by_key(|&i| (node_keys[i], positions[i]));
    }
    let sorted: Vec<Nodes> = edge_order.iter().map(|&e| relabelled[e]).collect();
    Part::primal(n, &sorted)
}

/// Maps every node `i` of `edge` to `index[i]`.
fn relabel(edge: Nodes, index: &[u8; 128]) -> Nodes {
    nodes_iter(edge).fold(0, |e, node| e | 1 << index[node])
}

/// Colour refinement rounds for canonical forms. More rounds cost more than
/// the extra cache hits they bring.
const CANONICAL_ROUNDS: usize = 3;

/// Colour refinement (1-dimensional Weisfeiler–Leman) on the incidence graph
/// of `edges` over nodes `0..n`, for a fixed number of rounds. Returns hashed
/// colours of nodes and edges.
///
/// Automorphic nodes (and edges) always get equal colours. Hash collisions can
/// only merge colour classes, never split them.
pub(crate) fn refine(n: usize, edges: &[Nodes], rounds: usize) -> (Vec<u64>, Vec<u64>) {
    let mut keys = initial_keys(n, edges);
    for _ in 0..rounds {
        refine_round(&mut keys, edges);
    }
    keys
}

/// Colour refinement until the colour classes are stable.
pub(crate) fn refine_stable(n: usize, edges: &[Nodes]) -> (Vec<u64>, Vec<u64>) {
    let mut keys = initial_keys(n, edges);
    let mut classes = distinct(&keys.0) + distinct(&keys.1);
    loop {
        refine_round(&mut keys, edges);
        let refined = distinct(&keys.0) + distinct(&keys.1);
        if refined == classes {
            return keys;
        }
        classes = refined;
    }
}

fn initial_keys(n: usize, edges: &[Nodes]) -> (Vec<u64>, Vec<u64>) {
    let mut node_keys = vec![0u64; n];
    for &e in edges {
        nodes_iter(e).for_each(|node| node_keys[node] += 1);
    }
    (
        node_keys,
        edges.iter().map(|e| e.count_ones() as u64).collect(),
    )
}

fn refine_round((node_keys, edge_keys): &mut (Vec<u64>, Vec<u64>), edges: &[Nodes]) {
    let mut mixed = [0u64; 128];
    for (mixed, &key) in mixed.iter_mut().zip(node_keys.iter()) {
        *mixed = mix(key);
    }
    for (key, &e) in edge_keys.iter_mut().zip(edges) {
        *key = nodes_iter(e).fold(mix(*key ^ 0xe11e), |acc, node| {
            acc.wrapping_add(mixed[node])
        });
    }
    for key in node_keys.iter_mut() {
        *key = mix(*key ^ 0x0de);
    }
    for (&key, &e) in edge_keys.iter().zip(edges) {
        let key = mix(key);
        nodes_iter(e).for_each(|node| node_keys[node] = node_keys[node].wrapping_add(key));
    }
}

fn distinct(keys: &[u64]) -> usize {
    let mut keys = keys.to_vec();
    keys.sort_unstable();
    keys.dedup();
    keys.len()
}

/// SplitMix64 finaliser.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The options of a canonical part, given as its lines over nodes `0..n`.
pub(crate) fn options(n: usize, lines: &[Nodes]) -> Vec<Vec<Part>> {
    let mut options: Vec<Vec<Part>> = moves(first_nodes(n), lines)
        .into_iter()
        .map(|take| parts(&reduce(lines.iter().map(|line| line & !take).collect())))
        .collect();
    options.sort_unstable();
    options.dedup();
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twins() {
        let mut classes = twin_classes(0b1111, &[0b0111, 0b1100]);
        classes.sort_unstable();
        assert_eq!(classes, vec![0b0011, 0b0100, 0b1000]);
    }

    #[test]
    fn heap_moves() {
        // A heap of five twins has five moves: take one to five nodes.
        assert_eq!(
            moves(0b11111, &[0b11111]),
            vec![0b1, 0b11, 0b111, 0b1111, 0b11111]
        );
    }

    #[test]
    fn components_split() {
        let components = components(vec![0b0011, 0b0110, 0b1_0000]);
        assert_eq!(components.len(), 2);
    }

    #[test]
    fn relabelled_paths_agree() {
        // The path a-b-c in two labellings.
        let first = parts(&[0b011, 0b110]);
        let second = parts(&[0b101, 0b110]);
        assert_eq!(first, second);
    }
}
