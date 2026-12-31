// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio
// Modified for Honeydew: vendored from Lemon Studio's `os-flp` crate (container layer only); `thiserror` derives
// replaced by plain `Display` impls, paths moved into `crate::flp`.

// spec: flp/container.md (Events; Exceptions to the range rule; Variable-length prefix)
// Kind labels agree with flp/coverage.md.

use std::fmt;

use super::error::ReadError;

/// How an event's value is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    U8,
    U16,
    U32,
    /// LEB128 length prefix, then that many payload bytes.
    Var,
    /// FL's extended IDs can have no payload at all.
    Empty,
}

impl Kind {
    /// Value size in bytes for fixed-size kinds. `None` means a length-prefixed value.
    pub fn fixed_size(self) -> Option<usize> {
        match self {
            Kind::U8 => Some(1),
            Kind::U16 => Some(2),
            Kind::U32 => Some(4),
            Kind::Empty => Some(0),
            Kind::Var => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::U8 => "u8",
            Kind::U16 => "u16",
            Kind::U32 => "u32",
            Kind::Var => "var",
            Kind::Empty => "empty",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// FL Studio writes an ID above 255 as this escape followed by a little-endian u32.
pub const EXTENDED_ID: u32 = 172;

/// Older FLP writers use event 172 itself with a one-byte value. The reader
/// supports that legacy spelling as well as the extended-ID escape.
pub const SIZE_EXCEPTIONS: &[(u32, Kind)] = &[(EXTENDED_ID, Kind::U8)];

/// The kind implied by an event ID, without the legacy event-172 exception.
///
/// IDs 0–255 use FL's traditional byte ranges. For an extended ID, the top
/// nibble has the same meaning as those ranges: 0 = one byte, 4 = two bytes,
/// 8 = four bytes, C = a LEB128 length prefix. The other nibbles have no data.
pub const fn range_kind(id: u32) -> Kind {
    if id > 255 {
        return match id >> 28 {
            0x0 => Kind::U8,
            0x4 => Kind::U16,
            0x8 => Kind::U32,
            0xC => Kind::Var,
            _ => Kind::Empty,
        };
    }
    match id {
        0..=63 => Kind::U8,
        64..=127 => Kind::U16,
        128..=191 => Kind::U32,
        192..=255 => Kind::Var,
        _ => Kind::Empty,
    }
}

/// The kind of an event ID, including the legacy event-172 exception.
pub fn kind_of(id: u32) -> Kind {
    SIZE_EXCEPTIONS
        .iter()
        .find(|&&(candidate, _)| candidate == id)
        .map_or_else(|| range_kind(id), |&(_, kind)| kind)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    U8(u8),
    U16(u16),
    U32(u32),
    Var {
        data: Vec<u8>,
        /// The exact length-prefix bytes read from the file. On write they are reused only
        /// if they still decode to `data.len()`; otherwise a minimal prefix is written.
        /// `None` for newly created events.
        prefix: Option<Vec<u8>>,
    },
    /// An extended ID with no payload (top nibbles other than 0, 4, 8 and C).
    Empty,
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Value::U8(_) => Kind::U8,
            Value::U16(_) => Kind::U16,
            Value::U32(_) => Kind::U32,
            Value::Var { .. } => Kind::Var,
            Value::Empty => Kind::Empty,
        }
    }

    /// A new variable-length value (minimal prefix on write).
    pub fn var(data: impl Into<Vec<u8>>) -> Self {
        Value::Var {
            data: data.into(),
            prefix: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// FL event IDs are u32 on the wire when an extended ID is used.
    pub id: u32,
    pub value: Value,
}

impl Event {
    /// Constructs an event with an ID of any width, including an extended ID.
    pub fn new(id: u32, value: Value) -> Self {
        Event { id, value }
    }

    /// Constructs an event with one of FL's traditional one-byte IDs.
    pub fn new_byte(id: u8, value: Value) -> Self {
        Event {
            id: u32::from(id),
            value,
        }
    }

    /// Explicit extended-ID constructor, useful at format boundaries.
    pub fn new_u32(id: u32, value: Value) -> Self {
        Event::new(id, value)
    }

    pub fn kind(&self) -> Kind {
        self.value.kind()
    }

    /// Fixed values widened to u32; `None` for variable-length or empty events.
    pub fn int_value(&self) -> Option<u32> {
        match self.value {
            Value::U8(v) => Some(v.into()),
            Value::U16(v) => Some(v.into()),
            Value::U32(v) => Some(v),
            Value::Var { .. } | Value::Empty => None,
        }
    }

    /// Payload of a variable-length event.
    pub fn data(&self) -> Option<&[u8]> {
        match &self.value {
            Value::Var { data, .. } => Some(data),
            _ => None,
        }
    }

    /// The length-prefix bytes this event will be written with.
    pub fn prefix_bytes(&self) -> Option<Vec<u8>> {
        match &self.value {
            Value::Var { data, prefix } => Some(match prefix {
                Some(p) if prefix_is_valid_for(p, data.len()) => p.clone(),
                _ => encode_varint(data.len() as u64),
            }),
            _ => None,
        }
    }

    /// Serialized size: ID (one byte or escape + u32) + value (+ prefix).
    pub fn encoded_len(&self) -> usize {
        let id_len: usize = if self.id > 255 { 5 } else { 1 };
        id_len
            + match &self.value {
                Value::U8(_) => 1,
                Value::U16(_) => 2,
                Value::U32(_) => 4,
                Value::Empty => 0,
                Value::Var { data, .. } => self.prefix_bytes().map_or(0, |p| p.len()) + data.len(),
            }
    }

    /// Appends the serialized event. The caller checks the kind against the ID.
    pub(crate) fn encode_into(&self, out: &mut Vec<u8>) {
        if self.id > 255 {
            out.push(EXTENDED_ID as u8);
            out.extend_from_slice(&self.id.to_le_bytes());
        } else {
            out.push(self.id as u8);
        }
        match &self.value {
            Value::U8(v) => out.push(*v),
            Value::U16(v) => out.extend_from_slice(&v.to_le_bytes()),
            Value::U32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Value::Empty => {}
            Value::Var { data, .. } => {
                out.extend_from_slice(&self.prefix_bytes().unwrap_or_default());
                out.extend_from_slice(data);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum VarintError {
    Truncated,
    Overflow,
}

/// Decodes an unsigned LEB128 value; returns (value, bytes consumed).
/// Non-minimal encodings are accepted.
pub(crate) fn read_varint(buf: &[u8]) -> Result<(u64, usize), VarintError> {
    let mut value: u64 = 0;
    let mut shift: u32 = 0;
    for (i, &b) in buf.iter().enumerate() {
        let group = u64::from(b & 0x7f);
        if shift >= 64 {
            if group != 0 {
                return Err(VarintError::Overflow);
            }
        } else {
            if (group << shift) >> shift != group {
                return Err(VarintError::Overflow);
            }
            value |= group << shift;
        }
        if b & 0x80 == 0 {
            return Ok((value, i + 1));
        }
        shift = shift.saturating_add(7);
    }
    Err(VarintError::Truncated)
}

/// Minimal unsigned LEB128 encoding.
pub(crate) fn encode_varint(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

fn prefix_is_valid_for(prefix: &[u8], len: usize) -> bool {
    matches!(read_varint(prefix), Ok((v, n)) if n == prefix.len() && v == len as u64)
}

/// Walks the events of an `FLdt` payload, yielding each event with its absolute offset.
/// Stops after the first error.
pub struct EventReader<'a> {
    buf: &'a [u8],
    pos: usize,
    base: usize,
    done: bool,
    /// Whether byte 172 is a literal legacy event ID rather than an escape.
    literal_172: bool,
}

impl<'a> EventReader<'a> {
    /// `base` is the absolute file offset of `payload[0]`, used in offsets and errors.
    ///
    /// FL 25.2.3 and later use the extended-ID escape; older projects can still
    /// contain a literal event 172 with a one-byte value. When the byte occurs,
    /// both readings are tried. A version event chooses between them, and a
    /// failed modern reading falls back to a valid legacy reading. Modern
    /// framing remains the default when the stream has no version event.
    pub fn new(payload: &'a [u8], base: usize) -> Self {
        if !payload.contains(&(EXTENDED_ID as u8)) {
            return Self::with_mode(payload, base, false);
        }
        let (modern_events, modern_error) = Self::parse_mode(payload, base, false);
        let (legacy_events, legacy_error) = Self::parse_mode(payload, base, true);
        // Only an event before the first framing-sensitive event can reliably
        // identify the format. A version decoded after a misread `0xAC` can be
        // arbitrary payload bytes, not evidence for either framing.
        let modern_version = version_before_framing(&modern_events, true);
        let legacy_version = version_before_framing(&legacy_events, false);
        let version = match (modern_version, legacy_version) {
            (Some((modern_at, modern)), Some((legacy_at, legacy))) => {
                Some(if modern_at <= legacy_at {
                    modern
                } else {
                    legacy
                })
            }
            (Some((_, version)), None) | (None, Some((_, version))) => Some(version),
            (None, None) => None,
        };
        let literal_172 = match version {
            // Extended IDs are a FL 25.2.3+ format. Do not hide a malformed
            // modern stream by accepting its legacy reading.
            Some(version) if version >= (25, 2, 3) => false,
            Some(_) => legacy_error.is_none(),
            None => {
                if let Some(error) = modern_error.as_ref() {
                    // Only reinterpret a modern failure at a 0xAC event
                    // boundary which the legacy reading actually treats as
                    // event 172. A failure later in the stream must not make
                    // damage disappear.
                    let at_boundary = legacy_events.iter().any(|(offset, event)| {
                        if event.id != EXTENDED_ID {
                            return false;
                        }
                        let consumed_as_extended =
                            modern_events.iter().any(|(modern_offset, modern_event)| {
                                *modern_offset == *offset && modern_event.id > 255
                            });
                        // A literal event 172 at the end needs only its value
                        // byte. If more bytes follow, a modern header overrun
                        // is damage, not evidence for a legacy reading.
                        let literal_at_end = error.offset() == *offset
                            && offset
                                .checked_sub(base)
                                .and_then(|start| payload.len().checked_sub(start))
                                == Some(2);
                        consumed_as_extended || literal_at_end
                    });
                    !matches!(error, ReadError::InvalidEventId { .. })
                        && legacy_error.is_none()
                        && at_boundary
                } else {
                    false
                }
            }
        };
        Self::with_mode(payload, base, literal_172)
    }

    fn with_mode(payload: &'a [u8], base: usize, literal_172: bool) -> Self {
        EventReader {
            buf: payload,
            pos: 0,
            base,
            done: false,
            literal_172,
        }
    }

    /// Reads one framing to the end or its first error, retaining events read
    /// before that error so the version probe can use them.
    fn parse_mode(
        payload: &'a [u8],
        base: usize,
        literal_172: bool,
    ) -> (Vec<(usize, Event)>, Option<ReadError>) {
        let mut events = Vec::new();
        let mut error = None;
        for read in Self::with_mode(payload, base, literal_172) {
            match read {
                Ok((offset, event)) => events.push((offset, event)),
                Err(err) => {
                    error = Some(err);
                    break;
                }
            }
        }
        (events, error)
    }

    fn read_one(&mut self) -> Result<(usize, Event), ReadError> {
        let start = self.pos;
        let offset = self.base + start;
        let first = self.buf[start];
        let (id, id_len) = if first as u32 == EXTENDED_ID && !self.literal_172 {
            let raw = self
                .buf
                .get(start + 1..start + 5)
                .ok_or(ReadError::EventOverrun {
                    offset,
                    id: EXTENDED_ID,
                    needed: 4,
                    available: self.buf.len().saturating_sub(start + 1),
                })?;
            let id = u32::from_le_bytes(raw.try_into().unwrap());
            if id <= 255 {
                return Err(ReadError::InvalidEventId { offset, id });
            }
            (id, 5)
        } else {
            (u32::from(first), 1)
        };
        let rest = &self.buf[start + id_len..];
        let kind = kind_of(id);
        let (value, used) = match kind.fixed_size() {
            Some(n) => {
                let Some(b) = rest.get(..n) else {
                    return Err(ReadError::EventOverrun {
                        offset,
                        id,
                        needed: n as u64,
                        available: rest.len(),
                    });
                };
                let v = match kind {
                    Kind::U8 => Value::U8(b[0]),
                    Kind::U16 => Value::U16(u16::from_le_bytes([b[0], b[1]])),
                    Kind::U32 => Value::U32(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Kind::Empty => Value::Empty,
                    Kind::Var => unreachable!(),
                };
                (v, n)
            }
            None => {
                let (len, plen) = read_varint(rest).map_err(|e| match e {
                    VarintError::Truncated => ReadError::PrefixTruncated { offset, id },
                    VarintError::Overflow => ReadError::PrefixOverflow { offset, id },
                })?;
                let after = &rest[plen..];
                let data = usize::try_from(len)
                    .ok()
                    .and_then(|n| after.get(..n))
                    .ok_or(ReadError::EventOverrun {
                        offset,
                        id,
                        needed: len,
                        available: after.len(),
                    })?;
                let v = Value::Var {
                    data: data.to_vec(),
                    prefix: Some(rest[..plen].to_vec()),
                };
                (v, plen + data.len())
            }
        };
        self.pos = start + id_len + used;
        Ok((offset, Event { id, value }))
    }
}

/// The FL release in a version event, with omitted minor and patch components
/// treated as zero. The event's payload is ASCII, not the UTF-16 project text.
fn version_of_event(event: &Event) -> Option<(u32, u32, u32)> {
    if event.id != 199 {
        return None;
    }
    let text = std::str::from_utf8(event.data()?).ok()?;
    let text = text.trim_end_matches('\0').trim();
    let mut parts = text.split('.');
    let major = parts.next()?.trim().parse().ok()?;
    let minor = parts
        .next()
        .and_then(|part| part.trim().parse().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|part| part.trim().parse().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

/// A version event is trustworthy only before the first event whose framing
/// differs between the modern and legacy readings. In particular, a `0xAC`
/// byte inside a variable-length payload is not a framing boundary.
fn version_before_framing(
    events: &[(usize, Event)],
    modern: bool,
) -> Option<(usize, (u32, u32, u32))> {
    let framing = events.iter().position(|(_, event)| {
        if modern {
            event.id > 255
        } else {
            event.id == EXTENDED_ID
        }
    });
    events
        .iter()
        .enumerate()
        .find_map(|(index, (offset, event))| {
            if framing.is_some_and(|framing| framing <= index) {
                return None;
            }
            version_of_event(event).map(|version| (*offset, version))
        })
}

impl Iterator for EventReader<'_> {
    type Item = Result<(usize, Event), ReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.pos >= self.buf.len() {
            return None;
        }
        let r = self.read_one();
        self.done = r.is_err();
        Some(r)
    }
}
