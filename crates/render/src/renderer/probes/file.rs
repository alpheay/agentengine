//! A bake as bytes, for the next start of the program.
use super::{Bake, Plan, Source, Sum};
use agentengine_gpu::Gpu;
use std::collections::HashMap;

const MAGIC: &[u8; 8] = b"probes 4";

fn words(out: &mut Vec<u8>, words: impl IntoIterator<Item = u32>) {
    words.into_iter().for_each(|word| out.extend_from_slice(&word.to_le_bytes()));
}

impl Bake {
    pub fn write(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let mut sources: Vec<_> = self.sums.iter().filter(|(_, sum)| sum.is_kept).collect();
        sources.sort_by_key(|(source, _)| *source);
        words(&mut out, [self.places.len(), self.depths.len(), self.parts.len(), sources.len()].map(|n| n as u32));
        words(&mut out, self.places.iter().copied());
        self.depths.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
        words(&mut out, self.parts.iter().copied());
        for (source, Sum { light, .. }) in sources {
            words(&mut out, [source.len() as u32]);
            words(&mut out, source.iter().copied());
            words(&mut out, light.iter().flatten().flatten().map(|v| v.to_bits()));
        }
        // Half a file is none, and one with a wrong byte neither.
        let hash = super::hash(&out);
        out.extend_from_slice(&hash.to_le_bytes());
        out
    }
    /// None for bytes of another version, or that are broken.
    pub fn read(gpu: &Gpu, key: &str, plan: Plan, bytes: &[u8]) -> Option<Self> {
        let (bytes, hash) = bytes.split_last_chunk()?;
        let mut rest = Rest(bytes);
        if rest.take(MAGIC.len())? != MAGIC || u64::from_le_bytes(*hash) != super::hash(bytes) {
            return None;
        }
        let [count, depths, parts, sources] = *rest.words(4)?.as_chunks().0.first()?;
        let [width, height] = plan.size();
        if (count as usize, depths, parts as usize) != (plan.count, width * height, plan.parts) {
            return None;
        }
        let count = plan.count;
        let places = rest.words(count)?;
        let depths =
            rest.take(depths as usize * 2)?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let parts = rest.words(plan.parts)?;
        let mut sums: HashMap<Source, Sum> = HashMap::new();
        for _ in 0..sources {
            let length = rest.word()? as usize;
            let source = rest.words(length)?;
            let light: Vec<f32> = rest.words(count.checked_mul(12)?)?.into_iter().map(f32::from_bits).collect();
            let light = light.as_chunks::<4>().0.as_chunks::<3>().0.to_vec();
            if source.is_empty() || light.as_flattened().as_flattened().iter().any(|v| !v.is_finite()) {
                return None;
            }
            sums.insert(source, Sum { light, is_kept: true });
        }
        if !rest.0.is_empty() {
            return None;
        }
        Some(Self { sums, ..Self::new(gpu, key.to_owned(), plan, places, depths, parts) })
    }
}

struct Rest<'a>(&'a [u8]);
impl<'a> Rest<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }
    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(*self.take(4)?.first_chunk()?))
    }
    fn words(&mut self, count: usize) -> Option<Vec<u32>> {
        let bytes = self.take(count.checked_mul(4)?)?;
        Some(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
    }
}
