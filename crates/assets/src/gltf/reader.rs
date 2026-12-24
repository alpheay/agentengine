//! The numbers behind the accessors of a glTF file.
use super::source::{Accessor, Document};
use agentengine_core::{Color, Fault, Result};
use std::borrow::Cow;
use std::cell::RefCell;

const I8: u32 = 5120;
const U8: u32 = 5121;
const I16: u32 = 5122;
const U16: u32 = 5123;
const U32: u32 = 5125;
const F32: u32 = 5126;

/// Larger claims come from a damaged file.
const LIMIT: usize = 1 << 28;

pub(super) struct Reader<'a> {
    pub document: &'a Document,
    pub buffers: Vec<Cow<'a, [u8]>>,
    /// What was left out so far.
    pub notes: RefCell<Vec<String>>,
}

impl Reader<'_> {
    pub fn note(&self, what: impl Into<String>) {
        let what = what.into();
        let mut notes = self.notes.borrow_mut();
        if !notes.contains(&what) {
            notes.push(what);
        }
    }

    fn accessor(&self, index: usize) -> Result<&Accessor> {
        self.document.accessors.get(index).ok_or_else(|| bad(index, "is missing"))
    }

    pub fn view(&self, index: usize) -> Option<&[u8]> {
        let view = self.document.buffer_views.get(index)?;
        let end = view.byte_offset.checked_add(view.byte_length)?;
        self.buffers.get(view.buffer)?.get(view.byte_offset..end)
    }

    /// The elements of an accessor without gaps, each `size` bytes.
    fn elements(&self, index: usize, size: usize) -> Result<Vec<u8>> {
        let accessor = self.accessor(index)?;
        let count = accessor.count;
        let all = count.checked_mul(size).filter(|all| *all <= LIMIT).ok_or_else(|| bad(index, "has no data"))?;
        let beyond = || bad(index, "reaches past the end of the data");
        let mut bytes = match accessor.buffer_view {
            None => vec![0; all],
            Some(view) => {
                let stride = self.document.buffer_views.get(view).and_then(|v| v.byte_stride).unwrap_or(size).max(size);
                let data = self.view(view).ok_or_else(|| bad(index, "has no data"))?;
                let data = data.get(accessor.byte_offset..).ok_or_else(beyond)?;
                if count > 0 && (count - 1).checked_mul(stride).is_none_or(|last| last > data.len().wrapping_sub(size))
                {
                    return Err(beyond());
                }
                if data.len() < size && count > 0 {
                    return Err(beyond());
                }
                if stride == size {
                    data[..all].to_vec()
                } else {
                    data.chunks(stride).take(count).flat_map(|row| &row[..size]).copied().collect()
                }
            }
        };
        if let Some(sparse) = &accessor.sparse {
            let kind = sparse.indices.component_type.unwrap_or(0);
            let wide = width(kind).ok_or_else(|| bad(index, "has sparse indices of an unknown type"))?;
            let part = |view: usize, offset: usize, size: usize| {
                self.view(view)?.get(offset..offset.checked_add(sparse.count.checked_mul(size)?)?)
            };
            let places = part(sparse.indices.buffer_view, sparse.indices.byte_offset, wide).ok_or_else(beyond)?;
            let values = part(sparse.values.buffer_view, sparse.values.byte_offset, size).ok_or_else(beyond)?;
            for (place, value) in places.chunks_exact(wide).zip(values.chunks_exact(size)) {
                let place = integer(place) as usize;
                if place >= count {
                    return Err(bad(index, "replaces an element that it does not have"));
                }
                bytes[place * size..][..size].copy_from_slice(value);
            }
        }
        Ok(bytes)
    }

    /// Elements of `N` numbers each, whatever they are stored as.
    pub fn numbers<const N: usize>(&self, index: usize, count: Option<usize>) -> Result<Vec<[f32; N]>> {
        let accessor = self.accessor(index)?;
        if components(&accessor.shape) != N {
            return Err(bad(index, &format!("is a {} and not {N} numbers", accessor.shape)));
        }
        if count.is_some_and(|count| count != accessor.count) {
            return Err(bad(index, "has another length than the positions"));
        }
        let kind = accessor.component_type;
        let wide = width(kind).ok_or_else(|| bad(index, &format!("has numbers of the unknown type {kind}")))?;
        let bytes = self.elements(index, N * wide)?;
        let (small, short) = if accessor.normalized { (127.0, 32767.0) } else { (1.0, 1.0) };
        let read = |b: &[u8]| match kind {
            F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            I8 => (f32::from(b[0] as i8) / small).max(if accessor.normalized { -1.0 } else { f32::MIN }),
            I16 => (f32::from(i16::from_le_bytes([b[0], b[1]])) / short).max(if accessor.normalized {
                -1.0
            } else {
                f32::MIN
            }),
            U8 if accessor.normalized => f32::from(b[0]) / 255.0,
            U16 if accessor.normalized => f32::from(u16::from_le_bytes([b[0], b[1]])) / 65535.0,
            _ => integer(b) as f32,
        };
        Ok(bytes.chunks_exact(N * wide).map(|row| std::array::from_fn(|i| read(&row[i * wide..]))).collect())
    }

    /// Whole numbers, `N` per element.
    pub fn integers<const N: usize>(&self, index: usize, count: Option<usize>) -> Result<Vec<[u32; N]>> {
        let accessor = self.accessor(index)?;
        let wide = width(accessor.component_type).filter(|_| [U8, U16, U32].contains(&accessor.component_type));
        let (Some(wide), true) = (wide, components(&accessor.shape) == N) else {
            return Err(bad(index, &format!("is a {} of type {}", accessor.shape, accessor.component_type)));
        };
        if count.is_some_and(|count| count != accessor.count) {
            return Err(bad(index, "has another length than the positions"));
        }
        let bytes = self.elements(index, N * wide)?;
        Ok(bytes.chunks_exact(N * wide).map(|row| std::array::from_fn(|i| integer(&row[i * wide..][..wide]))).collect())
    }

    /// Colours as sRGB numbers. Bytes are taken as they are, other numbers are linear, as glTF says.
    pub fn colors(&self, index: usize, count: usize) -> Result<Vec<[u8; 4]>> {
        let accessor = self.accessor(index)?;
        let opaque = accessor.shape == "VEC3";
        if accessor.component_type == U8 && accessor.normalized {
            let byte = |n: u32| n as u8;
            return if opaque {
                Ok(self
                    .integers::<3>(index, Some(count))?
                    .into_iter()
                    .map(|[r, g, b]| [r, g, b, 255].map(byte))
                    .collect())
            } else {
                Ok(self.integers::<4>(index, Some(count))?.into_iter().map(|c| c.map(byte)).collect())
            };
        }
        let rows = if opaque {
            self.numbers::<3>(index, Some(count))?.into_iter().map(|[r, g, b]| [r, g, b, 1.0]).collect()
        } else {
            self.numbers::<4>(index, Some(count))?
        };
        let byte = |n: f32| (n.clamp(0.0, 1.0) * 255.0).round() as u8;
        Ok(rows
            .into_iter()
            .map(|[r, g, b, a]| {
                let c = srgb([r, g, b, a]);
                [c.r, c.g, c.b, c.a].map(byte)
            })
            .collect())
    }

    /// Corners of triangles, turned clockwise.
    pub fn corners(&self, index: Option<usize>, mode: u32, vertices: u32) -> Result<Vec<u32>> {
        let mut corners: Vec<u32> = match index {
            Some(index) => self.integers::<1>(index, None)?.into_iter().map(|[i]| i).collect(),
            None => (0..vertices).collect(),
        };
        match mode {
            // A strip and a fan.
            5 if corners.len() >= 3 => {
                let turn = |(i, w): (usize, &[u32])| if i % 2 == 0 { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] };
                corners = corners.windows(3).enumerate().flat_map(turn).collect();
            }
            6 if corners.len() >= 3 => {
                let first = corners[0];
                corners = corners[1..].windows(2).flat_map(|w| [first, w[0], w[1]]).collect();
            }
            _ => {}
        }
        if !corners.len().is_multiple_of(3) || corners.iter().any(|c| *c >= vertices) {
            let which = index.map_or("a surface".into(), |index| format!("accessor {index}"));
            return Err(Fault::new(format!("{which} does not describe triangles of its {vertices} vertices"))
                .fix("export the model again"));
        }
        for face in corners.as_chunks_mut::<3>().0 {
            face.swap(1, 2);
        }
        Ok(corners)
    }
}

/// Linear numbers as an sRGB colour. White stays exactly white.
pub(super) fn srgb([r, g, b, a]: [f32; 4]) -> Color {
    let linear = Color { r, g, b, a };
    if [r, g, b] == [1.0; 3] { linear } else { linear.linear_to_srgb() }
}

fn bad(index: usize, what: &str) -> Fault {
    Fault::new(format!("accessor {index} {what}")).fix("export the model again")
}

fn width(component: u32) -> Option<usize> {
    match component {
        I8 | U8 => Some(1),
        I16 | U16 => Some(2),
        U32 | F32 => Some(4),
        _ => None,
    }
}

fn components(shape: &str) -> usize {
    match shape {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => 0,
    }
}

/// An unsigned number of 1, 2 or 4 bytes.
fn integer(bytes: &[u8]) -> u32 {
    bytes.iter().take(4).rev().fold(0, |n, b| n << 8 | u32::from(*b))
}

/// The content of a `data:` address.
pub(super) fn embedded(uri: &str) -> Option<Result<Vec<u8>>> {
    let (kind, text) = uri.strip_prefix("data:")?.split_once(',')?;
    let broken = || Fault::new("an embedded file is not valid base64").fix("export the model again");
    if !kind.ends_with(";base64") {
        return Some(Err(broken()));
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()) {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Some(Err(broken())),
        };
        bits = bits << 6 | u32::from(digit);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(Ok(out))
}

/// The path of a file that a glTF file in `folder` names, without `%20` and `..`.
pub(super) fn beside(folder: &str, uri: &str) -> String {
    let mut bytes = Vec::with_capacity(uri.len());
    let mut rest = uri.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = tail.get(..2).filter(|_| *first == b'%').and_then(|hex| std::str::from_utf8(hex).ok());
        if let Some(byte) = code.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            bytes.push(byte);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    let uri = String::from_utf8(bytes).unwrap_or_else(|_| uri.to_owned());
    let mut path: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in uri.split('/') {
        match part {
            "." | "" => {}
            ".." if path.last().is_some_and(|last| *last != "..") => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    path.join("/")
}
