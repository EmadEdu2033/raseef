//! Minimal effect graph nodes for `CompositionEffectFactory`: the compositor only needs to be
//! told which Direct2D effect it is and what its properties are.
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COMPOSITE_MODE_PLUS;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;

pub enum Value {
    F32(f32),
    U32(u32),
    Bool(bool),
    Floats(Vec<f32>),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    id: GUID,
    values: Vec<Value>,
    sources: Vec<IGraphicsEffectSource>,
}

impl Effect {
    pub fn saturation(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Effect { id: CLSID_D2D1Saturation, values: vec![Value::F32(amount)], sources: vec![source] }.into()
    }
    pub fn blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        // Deviation, optimisation (balanced), border (hard: no transparent edge creeping in).
        Effect { id: CLSID_D2D1GaussianBlur, values: vec![Value::F32(sigma), Value::U32(1), Value::U32(1)], sources: vec![source] }.into()
    }
    /// Mixed with a colour: `share` of it, 0–1.
    pub fn mixed(source: IGraphicsEffectSource, [r, g, b]: [f32; 3], share: f32) -> IGraphicsEffect {
        let k = 1.0 - share;
        #[rustfmt::skip]
        let m = vec![
            k, 0.0, 0.0, 0.0,
            0.0, k, 0.0, 0.0,
            0.0, 0.0, k, 0.0,
            0.0, 0.0, 0.0, 1.0,
            r * share, g * share, b * share, 0.0,
        ];
        Effect { id: CLSID_D2D1ColorMatrix, values: vec![Value::Floats(m), Value::U32(2), Value::Bool(true)], sources: vec![source] }.into()
    }
    /// Red from the first picture, green from the second, blue from the third: light split by an edge.
    pub fn prism(sources: [IGraphicsEffectSource; 3]) -> Result<IGraphicsEffect> {
        let mut parts = vec![];
        for (i, s) in sources.into_iter().enumerate() {
            // Rows are what goes in (r, g, b, a, 1), columns what comes out (r, g, b, a). Each brings a third
            // of the opacity: were it always opaque, smooth edges of a clip would turn black.
            let mut m = vec![0.0; 20];
            m[i * 4 + i] = 1.0;
            m[15] = 1.0 / 3.0;
            let one: IGraphicsEffect = Effect { id: CLSID_D2D1ColorMatrix, values: vec![Value::Floats(m), Value::U32(2), Value::Bool(true)], sources: vec![s] }.into();
            parts.push(one.cast()?);
        }
        Ok(Effect { id: CLSID_D2D1Composite, values: vec![Value::U32(D2D1_COMPOSITE_MODE_PLUS.0 as u32)], sources: parts }.into())
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match self.values.get(i as usize) {
            Some(Value::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(Value::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            Some(Value::Bool(v)) => PropertyValue::CreateBoolean(*v)?.cast(),
            Some(Value::Floats(v)) => PropertyValue::CreateSingleArray(v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(i as usize).cloned().ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
