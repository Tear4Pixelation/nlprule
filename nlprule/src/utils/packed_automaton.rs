//! A compact form of an [Automaton] for files, less than half as large as its bytes after a general compression.
//!
//! The automaton is visited from the root, each node at the first edge which leads to it. The next label, whether it is
//! the last one of the node, and whether the edge leads to a new node or which known one, are written with an adaptive
//! arithmetic coder. The probabilities depend on the previous labels and are learned from what was already
//! written, so the reader learns the same ones. This only uses integers, so it is the same on all platforms.
//!
//! Nodes are finished in the same order as in the original automaton, so reading creates exactly the same bytes.

use super::automaton::{write_node, Automaton, Node, END};

/// The probability of a one is a number of this many bits.
const PRECISION: u32 = 16;

/// `65536 / (1 + exp(-x))` for x from -8 to 8 in steps of 0.5
#[rustfmt::skip]
const LOGISTIC: [i32; 33] = [
    22, 36, 60, 98, 162, 267, 439, 720, 1179, 1921, 3108, 4971, 7812, 11955, 17625, 24743, 32768, 40793, 47911, 53581,
    57724, 60565, 62428, 63615, 64357, 64816, 65097, 65269, 65374, 65438, 65476, 65500, 65514,
];

/// The largest value of [logit], for the probability 1. One is 256.
const MAX_LOGIT: i32 = 2047;

fn logistic(value: i32) -> i32 {
    let value = value.max(-MAX_LOGIT).min(MAX_LOGIT) + 2048;
    let (index, rest) = ((value >> 7) as usize, value & 127);
    (LOGISTIC[index] * (128 - rest) + LOGISTIC[index + 1] * rest + 64) >> 7
}

/// The inverse of [logistic], for probabilities of 12 bits
fn logits() -> Vec<i16> {
    let mut value = -MAX_LOGIT;
    (0..1 << 12)
        .map(|probability| {
            while value < MAX_LOGIT && logistic(value) < probability << (PRECISION - 12) {
                value += 1;
            }
            value as i16
        })
        .collect()
}

/// Reads or writes bits which have a known probability.
enum Coder<'a> {
    Reader { bytes: &'a [u8], low: u32, high: u32, value: u32 },
    Writer { bytes: Vec<u8>, low: u32, high: u32 },
}

impl<'a> Coder<'a> {
    fn reader(bytes: &'a [u8]) -> Self {
        let mut coder = Coder::Reader { bytes, low: 0, high: u32::MAX, value: 0 };
        if let Coder::Reader { bytes, value, .. } = &mut coder {
            for _ in 0..4 {
                *value = *value << 8 | next_byte(bytes);
            }
        }
        coder
    }

    /// Writes the bit, or reads it and ignores the argument.
    #[inline]
    fn code(&mut self, bit: bool, probability: u32) -> bool {
        let middle = |low: u32, high: u32| low + ((high - low) as u64 * probability as u64 >> PRECISION) as u32;
        match self {
            Coder::Reader { bytes, low, high, value } => {
                let middle = middle(*low, *high);
                let bit = *value <= middle;
                if bit {
                    *high = middle;
                } else {
                    *low = middle + 1;
                }
                while (*low ^ *high) >> 24 == 0 {
                    *low <<= 8;
                    *high = *high << 8 | 0xff;
                    *value = *value << 8 | next_byte(bytes);
                }
                bit
            }
            Coder::Writer { bytes, low, high } => {
                let middle = middle(*low, *high);
                if bit {
                    *high = middle;
                } else {
                    *low = middle + 1;
                }
                while (*low ^ *high) >> 24 == 0 {
                    bytes.push((*high >> 24) as u8);
                    *low <<= 8;
                    *high = *high << 8 | 0xff;
                }
                bit
            }
        }
    }
}

/// Zeros follow after the end.
fn next_byte(bytes: &mut &[u8]) -> u32 {
    match bytes.split_first() {
        Some((byte, rest)) => {
            *bytes = rest;
            *byte as u32
        }
        None => 0,
    }
}

/// Predicts bits from several contexts, and learns how much each of them can be trusted.
struct Predictor<const CONTEXTS: usize> {
    /// For each context, probabilities of 22 bits and how often they were used in the lower 10 bits
    slots: Vec<u32>,
    mask: usize,
    weights: Vec<[i32; CONTEXTS]>,
}

/// Probabilities adapt to at least 1 / `MAX_USES` of the last bits.
const MAX_USES: u32 = 120;

impl<const CONTEXTS: usize> Predictor<CONTEXTS> {
    /// `size` is the number of slots for each context (a power of two), `sets` the number of sets of weights.
    fn new(size: usize, sets: usize) -> Self {
        Predictor {
            slots: vec![1 << 31; size * CONTEXTS],
            mask: size - 1,
            weights: vec![[(1 << 16) * 2 / (CONTEXTS as i32 + 1); CONTEXTS]; sets],
        }
    }

    /// Codes one bit, `offset` is added to each context.
    #[inline]
    fn code(&mut self, coder: &mut Coder, tables: &Tables, contexts: &[u32; CONTEXTS], offset: usize, set: usize, bit: bool) -> bool {
        let mut inputs = [0; CONTEXTS];
        let mut indices = [0; CONTEXTS];
        let mut sum = 0i64;
        let weights = &mut self.weights[set];
        for i in 0..CONTEXTS {
            indices[i] = i * (self.mask + 1) + ((contexts[i] as usize + offset) & self.mask);
            let slot = self.slots[indices[i]];
            // nothing is known in a new context
            if slot & 1023 != 0 {
                inputs[i] = tables.logits[(slot >> 20) as usize] as i32;
                sum += inputs[i] as i64 * weights[i] as i64;
            }
        }
        let probability = logistic((sum >> 16) as i32);
        let bit = coder.code(bit, probability as u32);

        let error = ((bit as i32) << PRECISION) - probability;
        for i in 0..CONTEXTS {
            weights[i] += (inputs[i] * (error >> 2) + (1 << 13)) >> 14;
            let slot = &mut self.slots[indices[i]];
            let (current, uses) = ((*slot >> 10) as i32, *slot & 1023);
            let target = if bit { (1 << 22) - 1 } else { 0 };
            let updated = current + ((target - current) as i64 * tables.rates[uses as usize] as i64 >> 16) as i32;
            *slot = (updated as u32) << 10 | (uses + 1).min(MAX_USES);
        }
        bit
    }
}

struct Tables {
    logits: Vec<i16>,
    /// How fast a probability adapts, for each number of uses
    rates: Vec<u32>,
}

/// How often each known node was the target of an edge, as a tree of sums.
struct Targets {
    sums: Vec<u32>,
    leaves: usize,
}

/// The weight of one use, compared to that of a node which was only used once
const USE_WEIGHT: u32 = 24;

impl Targets {
    fn new(nodes: usize) -> Self {
        let leaves = nodes.next_power_of_two();
        Targets { sums: vec![0; 2 * leaves], leaves }
    }

    fn add(&mut self, node: usize, weight: u32) {
        let mut index = node + self.leaves;
        while index > 0 {
            self.sums[index] += weight;
            index /= 2;
        }
    }

    fn code(&self, coder: &mut Coder, node: usize) -> usize {
        let mut index = 1;
        let mut level = self.leaves / 2;
        while level > 0 {
            let right = self.sums[2 * index + 1];
            let is_right = if right == 0 {
                false
            } else if right == self.sums[index] {
                true
            } else {
                let probability = ((right as u64) << PRECISION) / self.sums[index] as u64;
                coder.code(node & level != 0, (probability as u32).max(1).min((1 << PRECISION) - 1))
            };
            index = 2 * index + is_right as usize;
            level /= 2;
        }
        index - self.leaves
    }
}

/// The labels before an edge, the last one in the lowest byte
type Path = u64;

/// Hash of the last labels
fn hash(path: Path, length: u32) -> u32 {
    let labels = path & (u64::MAX >> (64 - 8 * length));
    ((labels + length as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as u32
}

/// Numbers of labels which decide what a likely known target is
const TARGET_CONTEXTS: [u32; 4] = [6, 4, 3, 2];

struct Packer<'a> {
    coder: Coder<'a>,
    tables: Tables,
    labels: Predictor<6>,
    last_edges: Predictor<4>,
    known_nodes: Predictor<4>,
    guesses: Predictor<3>,
    /// The last target after the same labels, for each of [TARGET_CONTEXTS]
    last_targets: Vec<u32>,
    targets: Targets,
    /// The position of each finished node
    positions: Vec<u32>,
    /// The automaton in its usual form
    bytes: Vec<u8>,
}

impl<'a> Packer<'a> {
    fn new(coder: Coder<'a>, nodes: usize) -> Self {
        // small automata do not need large tables
        let size = (nodes * 4).next_power_of_two().max(1 << 10).min(1 << 22);
        let mut targets = Targets::new(nodes + 1);
        targets.add(0, 1);
        Packer {
            coder,
            tables: Tables {
                logits: logits(),
                rates: (0..=MAX_USES).map(|uses| (1 << 17) / (2 * uses + 3)).collect(),
            },
            labels: Predictor::new(size, 256),
            last_edges: Predictor::new(size / 4, 4),
            known_nodes: Predictor::new(size / 4, 2),
            guesses: Predictor::new(size / 4, TARGET_CONTEXTS.len()),
            last_targets: vec![END; TARGET_CONTEXTS.len() * size / 4],
            targets,
            positions: Vec::with_capacity(nodes),
            bytes: Vec::new(),
        }
    }

    /// Writes the node and the ones after it, or reads them if there is none. Returns the position.
    fn node(&mut self, mut source: Option<Node>, path: Path) -> u32 {
        let mut edges = Vec::new();
        let mut previous = 0;
        loop {
            let edge = source.as_mut().and_then(|node| node.next_edge());
            let (label, target, is_last) = edge.unwrap_or((0, END, false));
            let label = self.label(label, path, previous, edges.len());
            let path = path << 8 | label as u64;
            let is_last = self.is_last(is_last, path, edges.len());
            let target = self.target(source, target, path, is_last);
            edges.push((label, target));
            previous = label;
            if is_last {
                break;
            }
        }
        let position = self.bytes.len() as u32;
        write_node(&mut self.bytes, &edges);
        self.positions.push(position);
        self.targets.add(self.positions.len(), 1);
        position
    }

    fn label(&mut self, label: u8, path: Path, previous: u8, index: usize) -> u8 {
        let later = (index > 0) as u32;
        let before = previous as u32 | later << 8;
        // each context has 256 slots next to each other for the bits of the label
        let slots = |hash: u32| hash.wrapping_mul(0x9E37_79B1) << 8;
        let contexts = [
            slots(before),
            slots(hash(path, 1) ^ before),
            slots(hash(path, 2) ^ before),
            slots(hash(path, 3) ^ before),
            slots(hash(path, 3) ^ later),
            slots(hash(path, 5) ^ before),
        ];
        let mut bits = 1;
        for shift in (0..8).rev() {
            let bit = label >> shift & 1 == 1;
            let bit = self.labels.code(&mut self.coder, &self.tables, &contexts, bits, bits, bit);
            bits = bits << 1 | bit as usize;
        }
        bits as u8
    }

    fn is_last(&mut self, is_last: bool, path: Path, index: usize) -> bool {
        let count = index.min(15) as u32;
        let salt = count.wrapping_mul(0x85EB_CA6B);
        let contexts = [
            count << 8 | path as u32 & 0xff,
            hash(path, 2) ^ salt,
            hash(path, 3) ^ salt,
            hash(path, 5) ^ salt,
        ];
        self.last_edges.code(&mut self.coder, &self.tables, &contexts, 0, index.min(3), is_last)
    }

    /// The end of an entry only depends on the label: the automata have no information about it, so it is coded like a
    /// known node.
    fn target(&mut self, source: Option<Node>, target: u32, path: Path, is_last: bool) -> u32 {
        let salt = (is_last as u32).wrapping_mul(0x85EB_CA6B);
        let contexts = [hash(path, 1) ^ salt, hash(path, 2) ^ salt, hash(path, 3) ^ salt, hash(path, 5) ^ salt];
        let is_known = target == END || (target as usize) < self.bytes.len();
        let is_known = self.known_nodes.code(&mut self.coder, &self.tables, &contexts, 0, is_last as usize, is_known);
        let size = self.last_targets.len() / TARGET_CONTEXTS.len();
        let mut slots = [0; TARGET_CONTEXTS.len()];
        for (i, length) in TARGET_CONTEXTS.iter().enumerate() {
            slots[i] = i * size + ((hash(path, *length) ^ salt) as usize & (size - 1));
        }
        let target = if is_known {
            self.known_target(target, path, &slots)
        } else {
            self.node(source.map(|node| node.at(target)), path)
        };
        for slot in &slots {
            self.last_targets[*slot] = target;
        }
        target
    }

    fn known_target(&mut self, target: u32, path: Path, slots: &[usize; TARGET_CONTEXTS.len()]) -> u32 {
        let mut tried = [None; TARGET_CONTEXTS.len()];
        for (i, slot) in slots.iter().enumerate() {
            let guess = self.last_targets[*slot];
            if tried[..i].contains(&Some(guess)) {
                continue;
            }
            tried[i] = Some(guess);
            let contexts = [*slot as u32, guess.wrapping_mul(0x9E37_79B1) >> 8, hash(path, 1) ^ i as u32];
            if self.guesses.code(&mut self.coder, &self.tables, &contexts, 0, i, guess == target) {
                return guess;
            }
        }
        // the end of an entry, or the number of a finished node
        let node = match target {
            END => 0,
            _ => self.positions.binary_search(&target).map_or(0, |node| node + 1),
        };
        let node = self.targets.code(&mut self.coder, node);
        self.targets.add(node, USE_WEIGHT);
        match node {
            0 => END,
            _ => self.positions[node - 1],
        }
    }
}

/// Packs an automaton with this number of nodes.
pub(super) fn pack(automaton: &Automaton, nodes: usize) -> Vec<u8> {
    let root = match automaton.root() {
        Some(root) => root,
        None => return Vec::new(),
    };
    let coder = Coder::Writer { bytes: Vec::new(), low: 0, high: u32::MAX };
    let mut packer = Packer::new(coder, nodes);
    packer.node(Some(root), 0);
    match packer.coder {
        Coder::Writer { mut bytes, high, .. } => {
            bytes.extend(&high.to_be_bytes());
            bytes
        }
        Coder::Reader { .. } => unreachable!(),
    }
}

/// Returns the bytes of the automaton and the position of its root.
pub(super) fn unpack(packed: &[u8], nodes: usize) -> (Vec<u8>, u32) {
    if nodes == 0 {
        return Default::default();
    }
    let mut packer = Packer::new(Coder::reader(packed), nodes);
    let root = packer.node(None, 0);
    packer.bytes.shrink_to_fit();
    (packer.bytes, root)
}
