//! Data that people write, such as scenes. It is kept as it is, and whoever uses it reads it.
use crate::assets::Asset;
use crate::blob;
use crate::manifest::Kind;
use agentengine_core::{Fault, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text(pub String);

fn read(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|_| Fault::new("the text is not UTF-8").fix("save it as UTF-8"))
}

pub(crate) fn cook(bytes: Vec<u8>) -> Result<Vec<u8>> {
    blob::pack(&(), read(bytes)?.into_bytes())
}

impl Asset for Text {
    const KIND: Kind = Kind::Text;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let ((), data) = blob::unpack(bytes)?;
        read(data).map(Self)
    }
}
