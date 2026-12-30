//! CPU implementation of the installed Smart Turn v3 checkpoint.
//! The architecture and preprocessing mirror the Mac's mlx-audio implementation.
//! xn is already used by the phone's Phonon engine and has native ARM kernels.
use std::{collections::HashMap, path::Path};
use xn::{tensor::TypedTensor, CpuDevice, CpuTensor as T, Result, Tensor};
// Avoid retaining five packed copies of this checkpoint alongside Phonon.
// Raw tensor products leave Phonon's own packed-weight policy untouched.
struct Linear {
    w: T<f32>,
    b: Option<T<f32>>,
}
impl Linear {
    fn new(w: T<f32>) -> Self {
        Self { w, b: None }
    }
    fn with_bias(mut self, b: T<f32>) -> Self {
        self.b = Some(b);
        self
    }
    fn forward(&self, x: &T<f32>) -> Result<T<f32>> {
        let y = x.matmul_t(&self.w)?;
        match &self.b {
            Some(b) => y.broadcast_add(b),
            None => Ok(y),
        }
    }
}
struct Weights(HashMap<String, TypedTensor<CpuDevice>>);
impl Weights {
    fn take(&mut self, name: &str, shape: &[usize]) -> Result<T<f32>> {
        let v = match self.0.remove(name) {
            Some(TypedTensor::F32(v)) => v,
            _ => return Err(xn::Error::msg(format!("missing F32 weight {name}"))),
        };
        if v.dims() != shape {
            return Err(xn::Error::msg(format!(
                "{name} has unexpected shape {:?}",
                v.dims()
            )));
        }
        Ok(v)
    }
    fn linear(&mut self, name: &str, input: usize, output: usize, bias: bool) -> Result<Linear> {
        let w = self.take(&format!("{name}.weight"), &[output, input])?;
        Ok(if bias {
            Linear::new(w).with_bias(self.take(&format!("{name}.bias"), &[output])?)
        } else {
            Linear::new(w)
        })
    }
    fn norm(&mut self, name: &str, width: usize) -> Result<Norm> {
        Ok(Norm {
            w: self.take(&format!("{name}.weight"), &[width])?,
            b: self.take(&format!("{name}.bias"), &[width])?,
        })
    }
    fn conv(&mut self, name: &str, input: usize, output: usize) -> Result<Conv> {
        Ok(Conv {
            w: self.take(&format!("{name}.weight"), &[output, input, 3])?,
            b: self.take(&format!("{name}.bias"), &[output])?,
        })
    }
}
struct Norm {
    w: T<f32>,
    b: T<f32>,
}
impl Norm {
    fn run(&self, x: &T<f32>) -> Result<T<f32>> {
        x.layer_norm(&self.w, &self.b, 1e-5)
    }
}
struct Conv {
    w: T<f32>,
    b: T<f32>,
}
impl Conv {
    fn run(&self, x: &T<f32>, stride: usize) -> Result<T<f32>> {
        x.conv1d(&self.w, Some(&self.b), stride, 1, 1, 1)?
            .gelu_erf()
    }
}
struct Layer {
    n1: Norm,
    n2: Norm,
    q: Linear,
    k: Linear,
    v: Linear,
    out: Linear,
    fc1: Linear,
    fc2: Linear,
}
impl Layer {
    fn load(w: &mut Weights, i: usize) -> Result<Self> {
        let p = format!("encoder.layers.{i}");
        Ok(Self {
            n1: w.norm(&format!("{p}.self_attn_layer_norm"), 384)?,
            n2: w.norm(&format!("{p}.final_layer_norm"), 384)?,
            q: w.linear(&format!("{p}.self_attn.q_proj"), 384, 384, true)?,
            k: w.linear(&format!("{p}.self_attn.k_proj"), 384, 384, false)?,
            v: w.linear(&format!("{p}.self_attn.v_proj"), 384, 384, true)?,
            out: w.linear(&format!("{p}.self_attn.out_proj"), 384, 384, true)?,
            fc1: w.linear(&format!("{p}.fc1"), 384, 1536, true)?,
            fc2: w.linear(&format!("{p}.fc2"), 1536, 384, true)?,
        })
    }
    fn run(&self, x: &T<f32>) -> Result<T<f32>> {
        let z = self.n1.run(x)?;
        let heads = |l: &Linear| -> Result<T<f32>> {
            l.forward(&z)?
                .reshape((1, 400, 6, 64))?
                .transpose(1, 2)?
                .contiguous()
        };
        let q = heads(&self.q)?.scale(0.125)?;
        let k = heads(&self.k)?;
        let v = heads(&self.v)?;
        let a = q
            .matmul_t(&k)?
            .softmax()?
            .matmul(&v)?
            .transpose(1, 2)?
            .contiguous()?
            .reshape((1, 400, 384))?;
        let x = x.add(&self.out.forward(&a)?)?;
        x.add(
            &self
                .fc2
                .forward(&self.fc1.forward(&self.n2.run(&x)?)?.gelu_erf()?)?,
        )
    }
}
pub struct SmartTurn {
    features: crate::features::Features,
    c1: Conv,
    c2: Conv,
    positions: T<f32>,
    layers: Vec<Layer>,
    norm: Norm,
    p1: Linear,
    p2: Linear,
    f1: Linear,
    fnorm: Norm,
    f2: Linear,
    f3: Linear,
}
impl SmartTurn {
    pub fn load(root: &Path) -> Result<Self> {
        Self::from_bytes(
            &std::fs::read(root.join("config.json"))?,
            &std::fs::read(root.join("model.safetensors"))?,
        )
    }
    pub fn from_bytes(config: &[u8], weights: &[u8]) -> Result<Self> {
        let cfg: serde_json::Value =
            serde_json::from_slice(config).map_err(|e| xn::Error::msg(e.to_string()))?;
        if cfg["model_type"] != "smart_turn"
            || cfg["sample_rate"] != 16000
            || cfg["max_audio_seconds"] != 8
        {
            return Err(xn::Error::msg("unsupported Smart Turn checkpoint"));
        }
        let raw = xn::safetensors::load_from_buffer(weights, &xn::CPU)?;
        let mut names = HashMap::new();
        for (name, tensor) in raw {
            if name.starts_with("val_") {
                continue;
            }
            let key = name
                .strip_prefix("inner.")
                .unwrap_or(&name)
                .replace("pool_attention.0.", "pool_attention_0.")
                .replace("pool_attention.2.", "pool_attention_2.")
                .replace("classifier.0.", "classifier_0.")
                .replace("classifier.1.", "classifier_1.")
                .replace("classifier.4.", "classifier_4.")
                .replace("classifier.6.", "classifier_6.");
            if names.insert(key, tensor).is_some() {
                return Err(xn::Error::msg("duplicate Smart Turn weight"));
            }
        }
        let mut w = Weights(names);
        let model = Self {
            features: Default::default(),
            c1: w.conv("encoder.conv1", 80, 384)?,
            c2: w.conv("encoder.conv2", 384, 384)?,
            positions: w.take("encoder.embed_positions.weight", &[400, 384])?,
            layers: (0..4)
                .map(|i| Layer::load(&mut w, i))
                .collect::<Result<Vec<_>>>()?,
            norm: w.norm("encoder.layer_norm", 384)?,
            p1: w.linear("pool_attention_0", 384, 256, true)?,
            p2: w.linear("pool_attention_2", 256, 1, true)?,
            f1: w.linear("classifier_0", 384, 256, true)?,
            fnorm: w.norm("classifier_1", 256)?,
            f2: w.linear("classifier_4", 256, 64, true)?,
            f3: w.linear("classifier_6", 64, 1, true)?,
        };
        if !w.0.is_empty() {
            return Err(xn::Error::msg(format!(
                "unexpected Smart Turn weights: {:?}",
                w.0.keys().collect::<Vec<_>>()
            )));
        }
        Ok(model)
    }
    pub fn features(&self, audio: &[f32]) -> Result<Vec<f32>> {
        self.features.extract(audio).map_err(xn::Error::msg)
    }
    pub fn probability(&self, audio: &[f32]) -> Result<f32> {
        self.from_features(self.features(audio)?)
    }
    pub fn from_features(&self, features: Vec<f32>) -> Result<f32> {
        if features.len() != 64000 || features.iter().any(|x| !x.is_finite()) {
            return Err(xn::Error::msg("expected 80 by 800 finite mel features"));
        }
        let x = Tensor::from_vec(features, (1, 80, 800), &xn::CPU)?;
        let mut x = self
            .c2
            .run(&self.c1.run(&x, 1)?, 2)?
            .transpose(1, 2)?
            .contiguous()?
            .broadcast_add(&self.positions)?;
        for layer in &self.layers {
            x = layer.run(&x)?;
        }
        let x = self.norm.run(&x)?;
        let weights = self
            .p2
            .forward(&self.p1.forward(&x)?.tanh()?)?
            .transpose(1, 2)?
            .contiguous()?
            .softmax()?;
        let pooled = weights.matmul(&x)?.reshape((1, 384))?;
        let out = self
            .f3
            .forward(
                &self
                    .f2
                    .forward(&self.fnorm.run(&self.f1.forward(&pooled)?)?.gelu_erf()?)?
                    .gelu_erf()?,
            )?
            .sigmoid()?;
        Ok(out.to_vec()?[0])
    }
}
