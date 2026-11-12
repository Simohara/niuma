//! The pure half of the stub: the packed layout, LZMA and the code filter, mirroring tools/pack.py.
//! Nothing here may panic: a panic's message would drag the formatting code into the stub, so every
//! index is a checked `get` and every failure is `None`.
//!
//! The packed file is the stub, the streams, the patches and the footer. The footer's 32-bit words:
//! the code's offset in the program, the code's size, the program's size, the number of patches, the
//! program's FNV-1a hash (two words), every stream's packed size, every stream's plain size, the
//! number of streams, and at the very end [`MAGIC`].
//!
//! Streams 0 to 8 are the code (see [`restore_code`]); the others, joined, are the rest of the program.
//! Every stream is one byte of LZMA properties and a raw LZMA stream.
//! A patch is three words: offset in the program, offset in this file, length. Those bytes (the icon)
//! are in the stub already, so the program's copy was zeroed before packing and is copied back.

pub const MAGIC: &[u8; 8] = b"NMPACK01";
const CODE_STREAMS: usize = 9;

/// Zeroed memory that is never freed (the stub exits when it is done), aligned for `u16`; null when out of it.
pub type Alloc = fn(usize) -> *mut u8;

fn bytes(alloc: Alloc, len: usize) -> Option<&'static mut [u8]> {
    let memory = alloc(len);
    // SAFETY: `alloc` returned `len` zeroed bytes of its own that nothing else refers to.
    (!memory.is_null()).then(|| unsafe { core::slice::from_raw_parts_mut(memory, len) })
}

fn words(alloc: Alloc, len: usize) -> Option<&'static mut [u16]> {
    let memory = alloc(len.checked_mul(2)?);
    // SAFETY: as in `bytes`, and the memory is aligned for u16.
    (!memory.is_null()).then(|| unsafe { core::slice::from_raw_parts_mut(memory.cast(), len) })
}

fn word(data: &[u8], index: usize) -> Option<usize> {
    let at = index.checked_mul(4)?;
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

// ---------- LZMA ----------

struct RangeDecoder<'a> {
    source: &'a [u8],
    at: usize,
    range: u32,
    code: u32,
}

impl RangeDecoder<'_> {
    fn next(&mut self) -> u32 {
        // Past the end the stream is damaged: the zeros decode to something the hash rejects.
        let byte = self.source.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        u32::from(byte)
    }

    fn normalize(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = (self.code << 8) | self.next();
        }
    }

    fn bit(&mut self, probability: &mut u16) -> u32 {
        let bound = (self.range >> 11) * u32::from(*probability);
        let bit = if self.code < bound {
            self.range = bound;
            *probability += (2048 - *probability) >> 5;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *probability -= *probability >> 5;
            1
        };
        self.normalize();
        bit
    }

    fn direct(&mut self, count: u32) -> u32 {
        let mut value = 0;
        for _ in 0..count {
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let borrow = 0u32.wrapping_sub(self.code >> 31);
            self.code = self.code.wrapping_add(self.range & borrow);
            self.normalize();
            value = (value << 1) + borrow.wrapping_add(1);
        }
        value
    }

    /// A bit tree of `count` levels whose probabilities start at `base`; the bits, first one highest.
    fn tree(&mut self, probabilities: &mut [u16], base: usize, count: u32) -> Option<u32> {
        let mut node = 1;
        for _ in 0..count {
            node = (node << 1) + self.bit(probabilities.get_mut(base + node as usize)?);
        }
        Some(node - (1 << count))
    }

    /// The same tree read with the first bit lowest.
    fn reverse_tree(&mut self, probabilities: &mut [u16], base: usize, count: u32) -> Option<u32> {
        let (mut node, mut value) = (1, 0);
        for index in 0..count {
            let bit = self.bit(probabilities.get_mut(base + node as usize)?);
            node = (node << 1) + bit;
            value |= bit << index;
        }
        Some(value)
    }

    fn length(&mut self, probabilities: &mut [u16], base: usize, position_state: usize) -> Option<u32> {
        if self.bit(probabilities.get_mut(base)?) == 0 {
            return self.tree(probabilities, base + 2 + (position_state << 3), 3);
        }
        if self.bit(probabilities.get_mut(base + 1)?) == 0 {
            return Some(8 + self.tree(probabilities, base + 130 + (position_state << 3), 3)?);
        }
        Some(16 + self.tree(probabilities, base + 258, 8)?)
    }
}

// Where each group of probabilities starts: 12 states, 16 position states, as in the LZMA specification.
const IS_MATCH: usize = 0;
const IS_REP: usize = IS_MATCH + (12 << 4);
const IS_REP_G0: usize = IS_REP + 12;
const IS_REP_G1: usize = IS_REP_G0 + 12;
const IS_REP_G2: usize = IS_REP_G1 + 12;
const IS_REP0_LONG: usize = IS_REP_G2 + 12;
const SLOT: usize = IS_REP0_LONG + (12 << 4);
const DISTANCE: usize = SLOT + (4 << 6);
const ALIGN: usize = DISTANCE + 115;
const LENGTH: usize = ALIGN + 16;
const REP_LENGTH: usize = LENGTH + 514;
const LITERAL: usize = REP_LENGTH + 514;

/// Decodes one stream (a properties byte, then raw LZMA) into exactly `out`.
fn lzma(source: &[u8], out: &mut [u8], alloc: Alloc) -> Option<()> {
    let properties = usize::from(*source.first()?);
    let (lc, lp, pb) = (properties % 9, properties / 9 % 5, properties / 45);
    if pb > 4 {
        return None;
    }
    let probabilities = words(alloc, LITERAL + (0x300 << (lc + lp)))?;
    probabilities.fill(1024);
    // The coder's first byte is always zero; the next four start the code.
    let mut coder = RangeDecoder {
        source,
        at: 2,
        range: u32::MAX,
        code: 0,
    };
    for _ in 0..4 {
        coder.code = (coder.code << 8) | coder.next();
    }
    let (mut state, mut at) = (0usize, 0usize);
    let mut reps = [0usize; 4];
    while at < out.len() {
        let position_state = at & ((1 << pb) - 1);
        if coder.bit(probabilities.get_mut(IS_MATCH + (state << 4) + position_state)?) == 0 {
            let previous = if at > 0 { usize::from(*out.get(at - 1)?) } else { 0 };
            let base = LITERAL + 0x300 * (((at & ((1 << lp) - 1)) << lc) + (previous >> (8 - lc)));
            let mut symbol = 1;
            if state >= 7 {
                let mut matched = u32::from(*out.get(at.checked_sub(reps[0] + 1)?)?);
                while symbol < 0x100 {
                    let match_bit = (matched >> 7) & 1;
                    matched <<= 1;
                    let bit = coder.bit(probabilities.get_mut(base + (((1 + match_bit) << 8) + symbol) as usize)?);
                    symbol = (symbol << 1) | bit;
                    if match_bit != bit {
                        break;
                    }
                }
            }
            while symbol < 0x100 {
                symbol = (symbol << 1) | coder.bit(probabilities.get_mut(base + symbol as usize)?);
            }
            *out.get_mut(at)? = symbol as u8;
            at += 1;
            state = match state {
                0..4 => 0,
                4..10 => state - 3,
                _ => state - 6,
            };
            continue;
        }
        let length;
        if coder.bit(probabilities.get_mut(IS_REP + state)?) != 0 {
            if coder.bit(probabilities.get_mut(IS_REP_G0 + state)?) == 0 {
                if coder.bit(probabilities.get_mut(IS_REP0_LONG + (state << 4) + position_state)?) == 0 {
                    state = if state < 7 { 9 } else { 11 };
                    *out.get_mut(at)? = *out.get(at.checked_sub(reps[0] + 1)?)?;
                    at += 1;
                    continue;
                }
            } else {
                let distance;
                if coder.bit(probabilities.get_mut(IS_REP_G1 + state)?) == 0 {
                    distance = reps[1];
                } else {
                    if coder.bit(probabilities.get_mut(IS_REP_G2 + state)?) == 0 {
                        distance = reps[2];
                    } else {
                        distance = reps[3];
                        reps[3] = reps[2];
                    }
                    reps[2] = reps[1];
                }
                reps[1] = reps[0];
                reps[0] = distance;
            }
            length = coder.length(probabilities, REP_LENGTH, position_state)?;
            state = if state < 7 { 8 } else { 11 };
        } else {
            reps = [0, reps[0], reps[1], reps[2]];
            length = coder.length(probabilities, LENGTH, position_state)?;
            state = if state < 7 { 7 } else { 10 };
            let slot = coder.tree(probabilities, SLOT + ((length.min(3) as usize) << 6), 6)?;
            let mut distance = slot;
            if slot >= 4 {
                let direct = (slot >> 1) - 1;
                distance = (2 | (slot & 1)) << direct;
                distance += if slot < 14 {
                    coder.reverse_tree(probabilities, DISTANCE + (distance - slot) as usize, direct)?
                } else {
                    (coder.direct(direct - 4) << 4) + coder.reverse_tree(probabilities, ALIGN, 4)?
                };
            }
            if distance == u32::MAX {
                break; // the end marker
            }
            reps[0] = distance as usize;
        }
        let from = at.checked_sub(reps[0] + 1)?;
        for index in 0..(length as usize + 2).min(out.len() - at) {
            *out.get_mut(at + index)? = *out.get(from + index)?;
        }
        at += length as usize + 2;
    }
    (at == out.len()).then_some(())
}

// ---------- the code filter ----------

/// Mirrors `encode_code` in tools/pack.py. Opcodes come from `code`; the operands of calls, jumps and
/// RIP-relative instructions that the packer made absolute come back from their own address stream
/// (0 call, 1 jump, 2 indirect, 3 data), where `flags` says so.
fn restore_code(code: &[u8], addresses: [&[u8]; 4], flags: [&[u8]; 4], out: &mut [u8]) -> Option<()> {
    let (mut at, mut written) = (0, 0);
    let (mut used, mut flagged) = ([0usize; 4], [0usize; 4]);
    while let Some(&byte) = code.get(at) {
        let peek = |ahead: usize| code.get(at + ahead).copied();
        let relative = |ahead: usize| peek(ahead).is_some_and(|modrm| modrm & 0xC7 == 5);
        // How many bytes of this instruction come before the operand, and the operand's stream.
        let (opcode, stream) = match byte {
            0xE8 => (1, Some(0)),
            0xE9 => (1, Some(1)),
            0x0F => match peek(1) {
                Some(0x80..=0x8F) => (2, Some(1)),
                Some(
                    0x10 | 0x11 | 0x28 | 0x29 | 0x6F | 0x7F | 0x2E | 0x2F | 0x54 | 0x57 | 0x58 | 0x59 | 0xB6 | 0xB7
                    | 0xBE | 0xBF | 0x1F | 0xAF,
                ) if relative(2) => (3, Some(3)),
                _ => (1, None),
            },
            0xFF if matches!(peek(1), Some(0x15 | 0x25)) => (2, Some(2)),
            0x8B | 0x8D | 0x89 | 0x3B | 0x39 | 0x03 | 0x2B | 0x0B | 0x33 | 0x85 | 0x83 | 0x80 | 0x81 | 0xC7 | 0xC6
            | 0x88 | 0x8A | 0x63 | 0x13 | 0x1B | 0x23
                if relative(1) =>
            {
                (2, Some(3))
            }
            _ => (1, None),
        };
        out.get_mut(written..written + opcode)?
            .copy_from_slice(code.get(at..at + opcode)?);
        at += opcode;
        written += opcode;
        if let Some(stream) = stream
            && written + 4 <= out.len()
        {
            let flag = *flags.get(stream)?.get(*flagged.get(stream)?)?;
            *flagged.get_mut(stream)? += 1;
            if flag == 1 {
                let from = *used.get(stream)?;
                let target = u32::from_be_bytes(addresses.get(stream)?.get(from..from + 4)?.try_into().ok()?);
                *used.get_mut(stream)? += 4;
                let operand = target.wrapping_sub(written as u32 + 4);
                out.get_mut(written..written + 4)?
                    .copy_from_slice(&operand.to_le_bytes());
                written += 4;
            }
        }
    }
    (written == out.len()).then_some(())
}

// ---------- the packed file ----------

/// The program packed at the end of `file`, or `None` when the file is damaged.
pub fn unpack(file: &'static [u8], alloc: Alloc) -> Option<&'static [u8]> {
    let end = file.len().checked_sub(MAGIC.len())?;
    if file.get(end..)? != MAGIC {
        return None;
    }
    let count = word(file.get(end.checked_sub(4)?..)?, 0)?;
    let footer = file.get(end.checked_sub(4 * (7 + 2 * count))?..end)?;
    let (code_start, code_size, total, patches) =
        (word(footer, 0)?, word(footer, 1)?, word(footer, 2)?, word(footer, 3)?);
    let hash = (word(footer, 4)? as u64) | ((word(footer, 5)? as u64) << 32);
    let packed = |index: usize| word(footer, 6 + index);
    let plain = |index: usize| word(footer, 6 + count + index);
    let mut payload = 0usize;
    for index in 0..count {
        payload = payload.checked_add(packed(index)?)?;
    }
    let patch_table = file.len().checked_sub(MAGIC.len() + footer.len() + 12 * patches)?;
    let mut next = patch_table.checked_sub(payload)?;

    let mut streams: [&[u8]; CODE_STREAMS] = [&[]; CODE_STREAMS];
    let rest = bytes(alloc, total.checked_sub(code_size)?)?;
    let mut filled = 0usize;
    for index in 0..count {
        let source = file.get(next..next + packed(index)?)?;
        next += source.len();
        if let Some(stream) = streams.get_mut(index) {
            let out = bytes(alloc, plain(index)?)?;
            lzma(source, out, alloc)?;
            *stream = out;
        } else {
            let out = rest.get_mut(filled..filled.checked_add(plain(index)?)?)?;
            filled += out.len();
            lzma(source, out, alloc)?;
        }
    }
    if filled != rest.len() {
        return None;
    }

    let program = bytes(alloc, total)?;
    let [code, a0, a1, a2, a3, f0, f1, f2, f3] = streams;
    program.get_mut(..code_start)?.copy_from_slice(rest.get(..code_start)?);
    restore_code(
        code,
        [a0, a1, a2, a3],
        [f0, f1, f2, f3],
        program.get_mut(code_start..code_start + code_size)?,
    )?;
    program
        .get_mut(code_start + code_size..)?
        .copy_from_slice(rest.get(code_start..)?);
    for index in 0..patches {
        let patch = file.get(patch_table + 12 * index..)?;
        let (to, from, length) = (word(patch, 0)?, word(patch, 1)?, word(patch, 2)?);
        program
            .get_mut(to..to.checked_add(length)?)?
            .copy_from_slice(file.get(from..from.checked_add(length)?)?);
    }
    (fnv1a(program) == hash).then_some(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alloc(len: usize) -> *mut u8 {
        Box::leak(vec![0u16; len / 2 + 1].into_boxed_slice())
            .as_mut_ptr()
            .cast()
    }

    #[test]
    fn unpacks_what_the_packer_packed() {
        // tools/pack.py --fixture writes both files: a small program-shaped input and its packed form.
        let program = unpack(include_bytes!("../tests/packed.bin"), alloc).expect("the fixture unpacks");
        assert_eq!(program, include_bytes!("../tests/plain.bin"));
    }

    #[test]
    fn rejects_a_damaged_file() {
        let mut damaged = include_bytes!("../tests/packed.bin").to_vec();
        let middle = damaged.len() / 2;
        damaged[middle] ^= 0x55;
        assert!(unpack(damaged.leak(), alloc).is_none());
        assert!(unpack(b"not packed", alloc).is_none());
    }

    #[test]
    fn restores_converted_operands_and_leaves_the_rest() {
        // call +1 at offset 0 (absolute 6), lea rax,[rip+2] at offset 6 (absolute 15), an unconverted call at the end.
        let code = [0xE8, 0x48, 0x8D, 0x05, 0x90, 0xE8, 1, 2, 3, 4];
        let original = [0xE8, 1, 0, 0, 0, 0x48, 0x8D, 0x05, 3, 0, 0, 0, 0x90, 0xE8, 1, 2, 3, 4];
        let addresses: [&[u8]; 4] = [&[0, 0, 0, 6], &[], &[], &[0, 0, 0, 15]];
        let flags: [&[u8]; 4] = [&[1, 0], &[], &[], &[1]];
        let mut out = [0; 18];
        assert_eq!(restore_code(&code, addresses, flags, &mut out), Some(()));
        assert_eq!(out, original);
        assert!(restore_code(&[0xE8], [&[]; 4], [&[1], &[], &[], &[]], &mut [0; 5]).is_none());
    }
}
