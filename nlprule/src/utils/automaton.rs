//! A minimal acyclic automaton for a set of byte strings.
//!
//! Equal endings of the strings are stored only once, so related entries take very little space. In contrast to the
//! `fst` crate, which only finds equal endings in a cache of limited size, the automaton is always minimal, which makes a
//! big difference for dictionaries. It is searched in its serialized form.
//!
//! ## Format
//!
//! The nodes are written in post-order, so the targets of a node are before the node, and the root is the last one.
//! A node is a list of edges, ordered by their label. An edge is the label, followed by a variable length integer:
//! the distance from the target to this node, and in the lowest bit whether this is the last edge of the node.
//! The distance zero stands for the end of an entry. No entry can be the start of another entry.

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Automaton {
    #[serde(with = "serde_bytes")]
    bytes: Vec<u8>,
    root: u32,
}

impl std::fmt::Debug for Automaton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Automaton({} bytes)", self.bytes.len())
    }
}

/// A node of an [Automaton]. Iterates over the edges as label and target, with no target at the end of an entry.
#[derive(Clone, Copy)]
pub(crate) struct Node<'a> {
    bytes: &'a [u8],
    start: u32,
    position: Option<u32>,
}

impl<'a> Iterator for Node<'a> {
    type Item = (u8, Option<Node<'a>>);

    fn next(&mut self) -> Option<Self::Item> {
        let mut position = self.position? as usize;
        let label = self.bytes[position];
        let mut value = 0;
        let mut shift = 0;
        loop {
            position += 1;
            let byte = self.bytes[position];
            value |= ((byte & 0x7f) as u32) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        self.position = Some(position as u32 + 1).filter(|_| value & 1 == 0);
        let target = match value >> 1 {
            0 => None,
            distance => Some(Node {
                bytes: self.bytes,
                start: self.start - distance,
                position: Some(self.start - distance),
            }),
        };
        Some((label, target))
    }
}

impl<'a> Node<'a> {
    /// The node after reading the bytes.
    pub fn follow(self, bytes: &[u8]) -> Option<Node<'a>> {
        bytes.iter().try_fold(self, |mut node, byte| {
            // the edges are ordered, so later ones can not match
            node.find(|(label, _)| label >= byte)
                .filter(|(label, _)| label == byte)?
                .1
        })
    }

    /// Calls the function with the rest of each entry in ascending order, until it returns `false`.
    /// Returns whether all entries were visited. `path` is the start of the rests.
    pub fn for_each(self, path: &mut Vec<u8>, visit: &mut impl FnMut(&[u8]) -> bool) -> bool {
        for (label, target) in self {
            path.push(label);
            let go_on = match target {
                Some(target) => target.for_each(path, visit),
                None => visit(path),
            };
            path.pop();
            if !go_on {
                return false;
            }
        }
        true
    }
}

impl Automaton {
    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The first node, if there are any entries.
    pub fn root(&self) -> Option<Node<'_>> {
        if self.is_empty() {
            return None;
        }
        Some(Node {
            bytes: &self.bytes,
            start: self.root,
            position: Some(self.root),
        })
    }
}

#[cfg(any(feature = "compile", test))]
pub(crate) mod build {
    use super::Automaton;
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};

    /// A map with a hash function which is simple, but fast for millions of short keys.
    pub type FastHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

    #[derive(Default)]
    pub struct FastHasher(u64);

    impl FastHasher {
        fn add(&mut self, value: u64) {
            self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    impl Hasher for FastHasher {
        fn write(&mut self, bytes: &[u8]) {
            for chunk in bytes.chunks(8) {
                let mut value = [0; 8];
                value[..chunk.len()].copy_from_slice(chunk);
                self.add(u64::from_le_bytes(value));
            }
        }

        fn write_u8(&mut self, value: u8) {
            self.add(value as u64);
        }

        fn write_u16(&mut self, value: u16) {
            self.add(value as u64);
        }

        fn write_u32(&mut self, value: u32) {
            self.add(value as u64);
        }

        fn write_usize(&mut self, value: usize) {
            self.add(value as u64);
        }

        fn finish(&self) -> u64 {
            // the map uses the highest and the lowest bits
            self.0 ^ self.0 >> 32
        }
    }

    /// Target of an edge at the end of an entry.
    const END: u32 = u32::MAX;

    /// Builds an [Automaton] from entries in ascending order.
    pub struct Builder {
        bytes: Vec<u8>,
        /// Edges of each finished node -> its position.
        finished: FastHashMap<Vec<(u8, u32)>, u32>,
        /// The nodes on the path of the last entry. The target of the last edge of each node is not known yet.
        open: Vec<Vec<(u8, u32)>>,
        /// Empty nodes to use again.
        unused: Vec<Vec<(u8, u32)>>,
        last: Vec<u8>,
    }

    impl Default for Builder {
        fn default() -> Self {
            Builder {
                bytes: Vec::new(),
                finished: Default::default(),
                open: vec![Vec::new()],
                unused: Vec::new(),
                last: Vec::new(),
            }
        }
    }

    impl Builder {
        /// Adds an entry.
        ///
        /// # Panics
        /// If the entry is not greater than the previous one, or if one of them is the start of the other.
        pub fn insert(&mut self, entry: &[u8]) {
            let common = entry
                .iter()
                .zip(&self.last)
                .take_while(|(byte, last)| byte == last)
                .count();
            assert!(
                self.last.is_empty() && !entry.is_empty()
                    || common < self.last.len()
                        && common < entry.len()
                        && entry[common] > self.last[common],
                "entries must be in order: {:?}, {:?}",
                String::from_utf8_lossy(&self.last),
                String::from_utf8_lossy(entry)
            );
            self.close(common);
            for label in &entry[common..] {
                self.open.last_mut().unwrap().push((*label, END));
                self.open.push(self.unused.pop().unwrap_or_default());
            }
            // the last edge points to the end instead of to a node
            self.unused.extend(self.open.pop());
            self.last.clear();
            self.last.extend_from_slice(entry);
        }

        /// Finishes all nodes after the one at this depth.
        fn close(&mut self, depth: usize) {
            while self.open.len() > depth + 1 {
                let mut node = self.open.pop().unwrap();
                let position = self.write(&node);
                node.clear();
                self.unused.push(node);
                self.open.last_mut().unwrap().last_mut().unwrap().1 = position;
            }
        }

        fn write(&mut self, node: &[(u8, u32)]) -> u32 {
            if let Some(position) = self.finished.get(node) {
                return *position;
            }
            let position = self.bytes.len() as u32;
            for (index, (label, target)) in node.iter().enumerate() {
                self.bytes.push(*label);
                let distance = if *target == END { 0 } else { position - target };
                assert!(distance < 1 << 31);
                let mut value = distance << 1 | (index + 1 == node.len()) as u32;
                while value >= 0x80 {
                    self.bytes.push(value as u8 | 0x80);
                    value >>= 7;
                }
                self.bytes.push(value as u8);
            }
            self.finished.insert(node.to_vec(), position);
            position
        }

        pub fn finish(mut self) -> Automaton {
            if self.last.is_empty() {
                return Automaton::default();
            }
            self.close(0);
            let node = self.open.pop().unwrap();
            let root = self.write(&node);
            Automaton {
                bytes: self.bytes,
                root,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build::Builder, *};

    #[test]
    fn entries() {
        let entries = ["a0", "ab0", "abc0", "abd0", "b0", "bc0", "bd0"];
        let mut builder = Builder::default();
        for entry in &entries {
            builder.insert(entry.as_bytes());
        }
        let automaton = builder.finish();
        // 0, 0cd, 0b and ab, with two bytes for each edge
        assert_eq!(automaton.bytes.len(), 2 * (1 + 3 + 2 + 2));

        let mut found = Vec::new();
        let root = automaton.root().unwrap();
        root.for_each(&mut Vec::new(), &mut |entry| {
            found.push(String::from_utf8(entry.to_vec()).unwrap());
            true
        });
        assert_eq!(found, entries);
        assert!(root.follow(b"ab").is_some());
        assert!(root.follow(b"bb").is_none() && root.follow(b"abc00").is_none());
    }

    #[test]
    fn empty() {
        assert!(Builder::default().finish().root().is_none());
    }
}
