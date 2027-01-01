//! Save-state container (header, ROM fingerprint, payload, checksum) and the
//! rewind buffer built on it.

use crate::Nes;
use std::collections::VecDeque;
use std::fmt;

const MAGIC: &[u8; 4] = b"RNST";
const VERSION: u8 = 1;
const HEADER_LEN: usize = 9;
const CHECKSUM_LEN: usize = 4;

/// Ten seconds at 60.1 frames per second.
pub const REWIND_FRAMES: usize = 601;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    /// Not a save state, damaged, or from an incompatible version.
    Invalid,
    /// The state belongs to a different cartridge.
    WrongRom,
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "save state is damaged or from another version",
            Self::WrongRom => "save state belongs to a different ROM",
        })
    }
}

impl std::error::Error for StateError {}

/// Visits every field in a fixed order; the implementor reads or writes it.
pub(crate) trait StateIo {
    fn bytes(&mut self, data: &mut [u8]);

    fn u8(&mut self, v: &mut u8) {
        self.bytes(std::slice::from_mut(v));
    }
    fn bool(&mut self, v: &mut bool) {
        let mut b = u8::from(*v);
        self.u8(&mut b);
        *v = b != 0;
    }
    fn u16(&mut self, v: &mut u16) {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b);
        *v = u16::from_le_bytes(b);
    }
    fn u32(&mut self, v: &mut u32) {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b);
        *v = u32::from_le_bytes(b);
    }
    fn u64(&mut self, v: &mut u64) {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b);
        *v = u64::from_le_bytes(b);
    }
    fn f32(&mut self, v: &mut f32) {
        let mut bits = v.to_bits();
        self.u32(&mut bits);
        *v = f32::from_bits(bits);
    }
}

/// Appends to a caller-provided buffer so that rewind can reuse one.
pub(crate) struct Writer<'a>(&'a mut Vec<u8>);

impl<'a> Writer<'a> {
    pub fn new(out: &'a mut Vec<u8>, fingerprint: u32) -> Self {
        out.clear();
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&fingerprint.to_le_bytes());
        Self(out)
    }

    pub fn finish(self) {
        let sum = fnv1a(self.0);
        self.0.extend_from_slice(&sum.to_le_bytes());
    }
}

impl StateIo for Writer<'_> {
    fn bytes(&mut self, data: &mut [u8]) {
        self.0.extend_from_slice(data);
    }
}

pub(crate) struct Reader<'a> {
    rest: &'a [u8],
    truncated: bool,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], fingerprint: u32) -> Result<Self, StateError> {
        if data.len() < HEADER_LEN + CHECKSUM_LEN || &data[..4] != MAGIC || data[4] != VERSION {
            return Err(StateError::Invalid);
        }
        let (body, sum) = data.split_at(data.len() - CHECKSUM_LEN);
        if fnv1a(body).to_le_bytes() != sum {
            return Err(StateError::Invalid);
        }
        if body[5..HEADER_LEN] != fingerprint.to_le_bytes() {
            return Err(StateError::WrongRom);
        }
        Ok(Self {
            rest: &body[HEADER_LEN..],
            truncated: false,
        })
    }

    pub fn finish(self) -> Result<(), StateError> {
        if self.truncated || !self.rest.is_empty() {
            return Err(StateError::Invalid);
        }
        Ok(())
    }
}

impl StateIo for Reader<'_> {
    fn bytes(&mut self, data: &mut [u8]) {
        match self.rest.split_at_checked(data.len()) {
            Some((head, tail)) => {
                data.copy_from_slice(head);
                self.rest = tail;
            }
            None => self.truncated = true,
        }
    }
}

pub(crate) fn fnv1a(data: &[u8]) -> u32 {
    data.iter().fold(0x811c_9dc5, |hash, &b| {
        (hash ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The last moments of play: the newest snapshot in full, and for each older
/// one the bytes that differ from its successor.
#[derive(Default)]
pub struct Rewind {
    newest: Vec<u8>,
    scratch: Vec<u8>,
    deltas: VecDeque<Box<[u8]>>,
}

impl Rewind {
    pub fn clear(&mut self) {
        self.newest.clear();
        self.deltas.clear();
    }

    /// Number of snapshots that [`Self::step_back`] can still return to.
    pub fn len(&self) -> usize {
        self.deltas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.deltas.is_empty()
    }

    /// Bytes held by the compressed history.
    pub fn size(&self) -> usize {
        self.newest.len() + self.deltas.iter().map(|delta| delta.len()).sum::<usize>()
    }

    /// Remembers the present. Call once per frame.
    pub fn record(&mut self, nes: &mut Nes) {
        nes.save_state_into(&mut self.scratch);
        if self.newest.len() == self.scratch.len() {
            if self.deltas.len() == REWIND_FRAMES {
                self.deltas.pop_front();
            }
            self.deltas.push_back(diff(&self.newest, &self.scratch));
        } else {
            self.deltas.clear();
        }
        std::mem::swap(&mut self.newest, &mut self.scratch);
    }

    /// Takes the machine back by one recorded frame. Returns false at the
    /// beginning of the recording.
    pub fn step_back(&mut self, nes: &mut Nes) -> bool {
        let Some(delta) = self.deltas.pop_back() else {
            return false;
        };
        apply(&mut self.newest, &delta);
        nes.load_state(&self.newest).is_ok()
    }
}

/// Equal bytes shorter than this stay inside a run; a new run costs as much.
const MIN_GAP: usize = 4;

/// Encodes `old ^ new` as runs: skip and length as `u16`, then the bytes.
fn diff(old: &[u8], new: &[u8]) -> Box<[u8]> {
    let mut out = Vec::new();
    let mut end = 0; // of the previous run
    let mut at = 0;
    while at < old.len() {
        // Most of a snapshot does not change; skip it a block at a time.
        if let (Some(a), Some(b)) = (old.get(at..at + 32), new.get(at..at + 32))
            && a == b
        {
            at += 32;
            continue;
        }
        if old[at] == new[at] {
            at += 1;
            continue;
        }
        let start = at;
        let mut last = at;
        while at < old.len() && at - last <= MIN_GAP && at - start < 0xffff {
            if old[at] != new[at] {
                last = at;
            }
            at += 1;
        }
        let mut skip = start - end;
        while skip > 0xffff {
            out.extend_from_slice(&[0xff, 0xff, 0, 0]);
            skip -= 0xffff;
        }
        out.extend_from_slice(&(skip as u16).to_le_bytes());
        out.extend_from_slice(&((last + 1 - start) as u16).to_le_bytes());
        out.extend((start..=last).map(|i| old[i] ^ new[i]));
        end = last + 1;
        at = end;
    }
    out.into()
}

fn apply(data: &mut [u8], mut delta: &[u8]) {
    let mut at = 0;
    while let Some((&[a, b, c, d], rest)) = delta.split_first_chunk() {
        at += usize::from(u16::from_le_bytes([a, b]));
        let (run, rest) = rest.split_at(u16::from_le_bytes([c, d]).into());
        for (byte, change) in data[at..].iter_mut().zip(run) {
            *byte ^= change;
        }
        at += run.len();
        delta = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_restores_the_old_data() {
        let old: Vec<u8> = (0..200_000u32).map(|i| ((i * 7) >> 3) as u8).collect();
        let mut new = old.clone();
        for i in [0, 1, 5, 6, 40, 41, 99, 70_000, 199_999] {
            new[i] ^= 0x5a;
        }
        new[100_000..180_000].fill(0);
        let delta = diff(&old, &new);
        assert!(delta.len() < 81_000);
        apply(&mut new, &delta);
        assert!(new == old);
    }

    #[test]
    fn equal_data_has_an_empty_diff() {
        assert!(diff(&[3; 1000], &[3; 1000]).is_empty());
    }
}
