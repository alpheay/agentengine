use crate::Texture;
use agentengine_core::{Basis, Color, Fault, Result, Transform3D, Vec2, Vec3, Vec4};
use std::{
    any::Any,
    sync::{Arc, RwLock},
};

#[derive(Clone, Debug)]
pub enum Uniform {
    Numbers(Vec<f64>, usize),
    Float(f32),
    Signed(i32),
    Unsigned(u32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Mat3([[f32; 3]; 3]),
    Mat4([[f32; 4]; 4]),
    Texture(Texture),
    Array(Vec<Self>),
}
macro_rules! uniform {
    ($($ty:ty=>$variant:ident),*)=>{$(impl From<$ty> for Uniform {
        fn from(v:$ty)->Self{Self::$variant(v.into())}
    })*}
}
uniform!(f32=>Float,i32=>Signed,u32=>Unsigned,Vec2=>Vec2,Vec3=>Vec3,Vec4=>Vec4,Color=>Vec4,Texture=>Texture);
impl From<bool> for Uniform {
    fn from(v: bool) -> Self {
        Self::Unsigned(v.into())
    }
}
impl From<Basis> for Uniform {
    fn from(v: Basis) -> Self {
        Self::Mat3(std::array::from_fn(|c| v.column(c).to_array()))
    }
}
impl From<Transform3D> for Uniform {
    fn from(v: Transform3D) -> Self {
        Self::Mat4(crate::Pose::from(v).matrix().map(|c| c.map(|v| v as f32)))
    }
}
impl<T: Into<Uniform>, const N: usize> From<[T; N]> for Uniform {
    fn from(a: [T; N]) -> Self {
        Self::Array(a.into_iter().map(Into::into).collect())
    }
}
pub trait Params: Default + Clone + Send + Sync + 'static {
    const SHADER: &'static str;
    fn fields(&self) -> Vec<(&'static str, Uniform)>;
}
#[doc(hidden)]
pub mod defaults {
    pub use crate::Texture::{Black as black, White as white};
}
/// Declare a shader's parameters in any order. Defaults belong to the declaration.
#[macro_export]
macro_rules! params {
    ($(#[$note:meta])* $vis:vis struct $name:ident($shader:literal) {
        $($(#[$hint:meta])* $field:ident : $ty:ty = $value:expr),* $(,)?
    })=>{
        $(#[$note])*
        #[derive(Clone,Debug)]
        $vis struct $name { $($(#[$hint])* pub $field:$ty),* }
        impl Default for $name {
            fn default()->Self{
                #[allow(unused_imports)]
                use $crate::defaults::*;
                Self{$($field:$value),*}
            }
        }
        impl $crate::Params for $name {
            const SHADER:&'static str=$shader;
            fn fields(&self)->Vec<(&'static str,$crate::Uniform)>{
                vec![$((stringify!($field).trim_start_matches("r#"),$crate::Uniform::from(self.$field.clone()))),*]
            }
        }
    };
}
type Fields = Vec<(String, Uniform)>;
struct Data {
    params: Box<dyn Any + Send + Sync>,
    // Reflect only when a renderer or inspection tool asks for the fields.
    reflect: fn(&dyn Any) -> Fields,
    revision: u64,
}
/// Clones share changes to the parameters. Priority and next pass are per use.
#[derive(Clone)]
pub struct Material {
    shader: Arc<str>,
    data: Arc<RwLock<Data>>,
    pub priority: i32,
    pub next_pass: Option<Arc<Material>>,
}
impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Material").field("shader", &self.shader).field("revision", &self.revision()).finish()
    }
}
impl Material {
    /// Import a recorded frame. Live views should use typed Params.
    pub fn imported(shader: &str, fields: Vec<(String, Uniform)>) -> Self {
        Self {
            shader: shader.into(),
            data: Arc::new(RwLock::new(Data {
                params: Box::new(fields),
                reflect: |p| p.downcast_ref::<Fields>().expect("imported fields").clone(),
                revision: 0,
            })),
            priority: 0,
            next_pass: None,
        }
    }
    pub(crate) fn key(&self) -> usize {
        Arc::as_ptr(&self.data) as usize
    }
    pub fn new<P: Params>(params: P) -> Self {
        Self {
            shader: P::SHADER.into(),
            data: Arc::new(RwLock::new(Data {
                params: Box::new(params),
                reflect: |p| {
                    p.downcast_ref::<P>()
                        .expect("declared parameter type")
                        .fields()
                        .into_iter()
                        .map(|(name, value)| (name.to_owned(), value))
                        .collect()
                },
                revision: 0,
            })),
            priority: 0,
            next_pass: None,
        }
    }
    pub fn shader(&self) -> &str {
        &self.shader
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }
    pub fn revision(&self) -> u64 {
        self.data.read().expect("material lock").revision
    }
    pub(crate) fn typed(&self) -> bool {
        !self.data.read().expect("material lock").params.is::<Fields>()
    }
    pub fn fields(&self) -> Vec<(String, Uniform)> {
        let d = self.data.read().expect("material lock");
        (d.reflect)(&*d.params)
    }
    pub fn get<P: Params>(&self) -> Option<P> {
        self.data.read().expect("material lock").params.downcast_ref().cloned()
    }
    pub fn set<P: Params>(&self, params: P) -> Result<()> {
        let mut d = self.data.write().expect("material lock");
        let stored = d
            .params
            .downcast_mut::<P>()
            .ok_or_else(|| Fault::new(format!("Wrong parameter type for {}", self.shader)))?;
        *stored = params;
        d.revision += 1;
        Ok(())
    }
    pub fn edit<P: Params>(&self, change: impl FnOnce(&mut P)) -> Result<()> {
        let mut params = self.get::<P>().ok_or_else(|| Fault::new("Wrong material type"))?;
        change(&mut params);
        self.set(params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[derive(Default, Clone)]
    struct Sky(f32);
    static REFLECTIONS: AtomicUsize = AtomicUsize::new(0);
    impl Params for Sky {
        const SHADER: &'static str = "sky";
        fn fields(&self) -> Vec<(&'static str, Uniform)> {
            REFLECTIONS.fetch_add(1, Ordering::Relaxed);
            vec![("time", self.0.into())]
        }
    }
    #[test]
    fn setting_sky_parameters_reuses_typed_storage() -> Result<()> {
        let m = Material::new(Sky::default());
        let address = || {
            let data = m.data.read().unwrap();
            std::ptr::from_ref(data.params.downcast_ref::<Sky>().unwrap())
        };
        let before = address();
        for i in 1..=100 {
            m.set(Sky(i as f32))?;
            assert_eq!(address(), before);
        }
        assert_eq!(m.revision(), 100);
        assert_eq!(REFLECTIONS.load(Ordering::Relaxed), 0);
        assert!(matches!(m.fields()[0].1, Uniform::Float(100.)));
        assert_eq!(REFLECTIONS.load(Ordering::Relaxed), 1);
        Ok(())
    }
}
