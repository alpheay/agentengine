//! Plain arrays of numbers, from NumPy `.npy` files, pictures of heights and tables of colors.
use crate::assets::Asset;
use crate::blob;
use crate::manifest::Kind;
use agentengine_core::{Fault, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumberType {
    I32,
    F32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Numbers {
    pub kind: NumberType,
    /// Outermost dimension first.
    pub shape: Vec<usize>,
    #[serde(skip)]
    data: Vec<u8>,
}

impl Numbers {
    /// The numbers row by row, or nothing if they are not 32-bit floats.
    pub fn floats(&self) -> Option<Vec<f32>> {
        (self.kind == NumberType::F32).then(|| bytemuck::pod_collect_to_vec(&self.data))
    }

    /// The numbers row by row, or nothing if they are not 32-bit integers.
    pub fn integers(&self) -> Option<Vec<i32>> {
        (self.kind == NumberType::I32).then(|| bytemuck::pod_collect_to_vec(&self.data))
    }

    pub(crate) fn of(shape: Vec<usize>, numbers: impl IntoIterator<Item = f32>) -> Result<Self> {
        let data = numbers.into_iter().flat_map(f32::to_le_bytes).collect();
        Self { kind: NumberType::F32, shape, data }.checked()
    }

    fn checked(self) -> Result<Self> {
        let count = self.shape.iter().try_fold(4usize, |n, side| n.checked_mul(*side));
        if count != Some(self.data.len()) {
            return Err(Fault::new(format!("{} bytes do not fill the shape {:?}", self.data.len(), self.shape)));
        }
        Ok(self)
    }

    pub(crate) fn encode(mut self) -> Result<Vec<u8>> {
        let data = std::mem::take(&mut self.data);
        blob::pack(&self, data)
    }
}

impl Asset for Numbers {
    const KIND: Kind = Kind::Numbers;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let (mut numbers, data): (Self, _) = blob::unpack(bytes)?;
        numbers.data = data;
        numbers.checked()
    }
}

/// Version 1 of the format, little endian, rows first.
pub(crate) fn cook(bytes: &[u8]) -> Result<Numbers> {
    let bad =
        |what: &str| Fault::new(format!("{what} in a .npy file")).fix("save it with numpy.save as float32 or int32");
    let rest = bytes.strip_prefix(b"\x93NUMPY\x01\x00").ok_or_else(|| bad("no version 1 header"))?;
    let (length, rest) = rest.split_first_chunk::<2>().ok_or_else(|| bad("no header"))?;
    let (header, data) =
        rest.split_at_checked(u16::from_le_bytes(*length) as usize).ok_or_else(|| bad("short header"))?;
    let header = std::str::from_utf8(header).map_err(|_| bad("unreadable header"))?;
    let kind = if header.contains("'<f4'") {
        NumberType::F32
    } else if header.contains("'<i4'") {
        NumberType::I32
    } else {
        return Err(bad("another number type"));
    };
    if !header.contains("'fortran_order': False") {
        return Err(bad("columns first"));
    }
    let shape =
        header.split_once("'shape': (").and_then(|(_, rest)| rest.split_once(')')).ok_or_else(|| bad("no shape"))?.0;
    let shape = shape
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().map_err(|_| bad("a wrong shape")))
        .collect::<Result<_>>()?;
    Numbers { kind, shape, data: data.to_vec() }.checked()
}

/// The grey of a picture with 8 or 16 bits as numbers from 0 to 1, row by row.
pub(crate) fn heights(bytes: &[u8]) -> Result<Numbers> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map_err(|e| {
        Fault::new(format!("this picture of heights cannot be read: {e}")).fix("save it as a PNG with 16 bits of grey")
    })?;
    let grey = image.into_luma16();
    let shape = vec![grey.height() as usize, grey.width() as usize];
    Numbers::of(shape, grey.as_raw().iter().map(|v| f32::from(*v) / 65535.))
}

#[cfg(test)]
pub(crate) fn sample_file() -> Vec<u8> {
    let header = "{'descr': '<i4', 'fortran_order': False, 'shape': (2, 3), }\n";
    let mut file = b"\x93NUMPY\x01\x00".to_vec();
    file.extend((header.len() as u16).to_le_bytes());
    file.extend(header.bytes());
    file.extend([1i32, 2, 3, 4, 5, -6].iter().flat_map(|n| n.to_le_bytes()));
    file
}

#[test]
fn a_picture_of_heights_keeps_its_16_bits() {
    let picture = image::ImageBuffer::<image::Luma<u16>, _>::from_vec(3, 1, vec![0u16, 257, 65535]).unwrap();
    let mut file = std::io::Cursor::new(Vec::new());
    image::DynamicImage::from(picture).write_to(&mut file, image::ImageFormat::Png).unwrap();
    let numbers = Numbers::decode("", &heights(file.get_ref()).unwrap().encode().unwrap()).unwrap();
    assert_eq!((numbers.shape.as_slice(), numbers.floats()), (&[1, 3][..], Some(vec![0., 257. / 65535., 1.])));
}

#[test]
fn reads_what_numpy_writes() {
    let mut file = sample_file();
    let numbers = Numbers::decode("", &cook(&file).unwrap().encode().unwrap()).unwrap();
    assert_eq!(
        (numbers.shape.as_slice(), numbers.integers(), numbers.floats()),
        (&[2, 3][..], Some(vec![1, 2, 3, 4, 5, -6]), None)
    );
    file.pop();
    assert!(cook(&file).is_err());
}
