//! Silero VAD v6's 16 kHz network, computed here in plain Rust from the
//! pinned model's own numbers (the vision program's CPU goal, 17 Dec). Under
//! tract a window the model read cost lamp-9e5f's small cores 1.84 ms (the
//! eyes' own minute line, 17 Dec: 5.75% of a core at 1875 windows a minute,
//! the eyes' largest cost after the frames) for about 0.68 M multiply-adds.
//! The file's graph must be the pinned one's, node for node ([`GRAPH`]):
//! this computes that graph and no other. What makes it cheaper, as the
//! lamp's stage bench measured it on both kinds of core (18 Dec,
//! lamp-vision-evals `data/silero-fast-20261217/stages-kit/`):
//!
//! - **STFT:** the file's 258 basis rows are the 256-point DFT under a
//!   periodic Hann window, to the float's rounding (7.7e-8 at most in the
//!   pinned file; [`Net::from_weights`] refuses a basis further than
//!   [`BASIS_TOLERANCE`] from it, or with a NaN). So a frame's 129
//!   magnitudes are a 256-point FFT of the frame under the file's own
//!   window (the basis's first row), in f64: about 10 thousand operations a
//!   frame in place of the basis's 66 thousand multiply-adds and 264 KB.
//! - **Convolutions:** each output's three taps are read once and taken
//!   against all the layer's frames at once ([`dots`]), not once a frame.
//! - **LSTM cell:** each gate's two weight rows are one row of 256 against
//!   the features and the hidden state together, one row at a time, so the
//!   weights are one stream from memory: four rows at a time read four
//!   streams, which the small cores (Cortex-A55) do not fetch ahead, and
//!   the LSTM alone then took longer than all of tract's window.
//! - **Sums:** on the lamp in aarch64's own vector instructions
//!   ([`dots_neon`]): the compiler's own vectorising gave the small cores
//!   two-lane, de-interleaving loads.
//!
//! The graph (`models/speech/SOURCE.md`; 84 ONNX nodes, no `If`), as the
//! pinned file has it, one window of [`INPUT`] samples (64 of context, then
//! 512) and the state carried:
//!
//! 1. **STFT:** the input reflected 64 samples to the right (640), four
//!    frames of 256 every 128 multiplied by the 258 rows of
//!    `model.stft.forward_basis_buffer` (a convolution, stride 128); each
//!    bin's magnitude from its real (rows 0 to 128) and imaginary (129 to
//!    257) parts: 129 bins by 4 frames.
//! 2. **Encoder:** four convolutions of kernel 3, padding 1, each followed
//!    by ReLU: 129 to 128 (stride 1), 128 to 64 (stride 2), 64 to 64 (stride
//!    2), 64 to 128 (stride 1); 4, 2, 1 and 1 frames.
//! 3. **Decoder:** an LSTM cell of 128 (`weight_ih`, `weight_hh` and their
//!    biases; gates in the order input, forget, cell, output) on the one
//!    frame, then ReLU, a 1x1 convolution to one value and a sigmoid: the
//!    probability. The new state is the cell's hidden and cell values.
//!
//! The sums run in another order than tract's or ONNX Runtime's (eight
//! lanes at a time, fused multiply-adds on the lamp), so a probability
//! differs from theirs by float rounding only (docs/eyes.md "The network
//! computed here").

use std::collections::HashMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A window as the network takes it: the 64 samples before it, then its 512.
pub const INPUT: usize = 576;
/// The LSTM's width: the state is this many hidden values, then as many cell values.
pub const HIDDEN: usize = 128;
/// The STFT's frame, hop, bins and reflected padding on the right.
const FRAME: usize = 256;
const HOP: usize = 128;
const BINS: usize = 129;
const PADDED: usize = INPUT + 64;
/// Frames the STFT gives a window: (640 - 256) / 128 + 1.
const FRAMES: usize = (PADDED - FRAME) / HOP + 1;
/// Each encoder layer's frames out: kernel 3, padding 1, strides 1, 2, 2, 1.
const OUT: [usize; 4] = [
    FRAMES,
    (FRAMES - 1) / 2 + 1,
    (FRAMES - 1) / 4 + 1,
    (FRAMES - 1) / 4 + 1,
];
const _: () = assert!(FRAMES == 4 && OUT[0] == 4 && OUT[1] == 2 && OUT[2] == 1 && OUT[3] == 1);
/// The gates of the LSTM cell, each [`HIDDEN`] wide.
const GATES: usize = 4 * HIDDEN;
/// How far the file's STFT basis may be from the windowed DFT the FFT
/// computes, in any value: a float's rounding of values up to 1 is 6e-8.
pub const BASIS_TOLERANCE: f64 = 1e-6;

/// The pinned file's graph: its 84 nodes' operations, in the file's order
/// (models/speech/SOURCE.md). [`Net::from_onnx`] refuses a file whose graph
/// is another, so a new Silero with the same weights' names and shapes but
/// a changed graph is never computed as this one ([`check_graph`]).
pub const GRAPH: [&str; 84] = [
    "Constant",
    "Constant",
    "ConstantOfShape",
    "Concat",
    "Constant",
    "Reshape",
    "Constant",
    "Constant",
    "Constant",
    "Constant",
    "Slice",
    "Transpose",
    "Constant",
    "Reshape",
    "Cast",
    "Pad",
    "Constant",
    "Constant",
    "Unsqueeze",
    "Conv",
    "Constant",
    "Constant",
    "Constant",
    "Constant",
    "Constant",
    "Slice",
    "Cast",
    "Constant",
    "Constant",
    "Constant",
    "Constant",
    "Slice",
    "Cast",
    "Constant",
    "Pow",
    "Constant",
    "Pow",
    "Add",
    "Sqrt",
    "Conv",
    "Relu",
    "Conv",
    "Relu",
    "Conv",
    "Relu",
    "Conv",
    "Relu",
    "Gather",
    "Gather",
    "Gather",
    "Gemm",
    "Gemm",
    "Add",
    "Constant",
    "Split",
    "Sigmoid",
    "Sigmoid",
    "Tanh",
    "Sigmoid",
    "Mul",
    "Mul",
    "Add",
    "Tanh",
    "Mul",
    "Constant",
    "Unsqueeze",
    "Cast",
    "Constant",
    "Unsqueeze",
    "Constant",
    "Unsqueeze",
    "Concat",
    "Relu",
    "Conv",
    "Sigmoid",
    "Constant",
    "Squeeze",
    "ReduceMean",
    "Constant",
    "Unsqueeze",
    "Constant",
    "Mul",
    "Cast",
    "Add",
];

/// The initializers by name, each its shape and values, and the shape the
/// network takes of each: anything else in the file is refused.
pub const WEIGHTS: [(&str, &[usize]); 15] = [
    ("model.stft.forward_basis_buffer", &[258, 1, 256]),
    ("model.encoder.0.reparam_conv.weight", &[128, 129, 3]),
    ("model.encoder.0.reparam_conv.bias", &[128]),
    ("model.encoder.1.reparam_conv.weight", &[64, 128, 3]),
    ("model.encoder.1.reparam_conv.bias", &[64]),
    ("model.encoder.2.reparam_conv.weight", &[64, 64, 3]),
    ("model.encoder.2.reparam_conv.bias", &[64]),
    ("model.encoder.3.reparam_conv.weight", &[128, 64, 3]),
    ("model.encoder.3.reparam_conv.bias", &[128]),
    ("model.decoder.rnn.weight_ih", &[512, 128]),
    ("model.decoder.rnn.weight_hh", &[512, 128]),
    ("model.decoder.rnn.bias_ih", &[512]),
    ("model.decoder.rnn.bias_hh", &[512]),
    ("model.decoder.decoder.2.weight", &[1, 128, 1]),
    ("model.decoder.decoder.2.bias", &[1]),
];

/// One encoder layer: weights reordered to output, tap, input, so each
/// output's sum over a tap is one run of contiguous numbers.
struct Conv {
    inputs: usize,
    outputs: usize,
    stride: usize,
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Conv {
    /// From ONNX's output, input, tap order.
    fn new(weight: &[f32], bias: &[f32], outputs: usize, inputs: usize, stride: usize) -> Self {
        let mut reordered = vec![0.0; outputs * 3 * inputs];
        for o in 0..outputs {
            for i in 0..inputs {
                for k in 0..3 {
                    reordered[(o * 3 + k) * inputs + i] = weight[(o * inputs + i) * 3 + k];
                }
            }
        }
        Self {
            inputs,
            outputs,
            stride,
            weight: reordered,
            bias: bias.to_vec(),
        }
    }

    /// `padded` holds the input's frames as rows of [`Conv::inputs`] values,
    /// with a zero row before and after them (the padding of 1); output
    /// frame `t`'s values go, after ReLU, to `out`'s row `t + 1` of a buffer
    /// laid out the same way for the next layer (or row `t` when
    /// `out_padded` is false). Each output's taps are read once, for all
    /// `F` frames out.
    fn run<const F: usize>(&self, padded: &[f32], out: &mut [f32], out_padded: bool) {
        let inputs = self.inputs;
        for o in 0..self.outputs {
            let mut sums = [0.0f32; F];
            for k in 0..3 {
                let taps = &self.weight[(o * 3 + k) * inputs..(o * 3 + k + 1) * inputs];
                let rows: [&[f32]; F] = std::array::from_fn(|t| {
                    let from = (t * self.stride + k) * inputs;
                    &padded[from..from + inputs]
                });
                for (sum, part) in sums.iter_mut().zip(dots(taps, rows)) {
                    *sum += part;
                }
            }
            for (t, sum) in sums.iter().enumerate() {
                let row = if out_padded { t + 1 } else { t };
                out[row * self.outputs + o] = (sum + self.bias[o]).max(0.0);
            }
        }
    }
}

/// The STFT as a 256-point FFT under the file's own window.
struct Stft {
    /// The basis's first row: the window itself (its bin 0 is cos 0).
    window: [f64; FRAME],
    /// e^(-2 pi i m / 256) for m below 128, as (cos, sin).
    twiddles: [(f64, f64); FRAME / 2],
    /// Where each sample goes before the butterflies: its index's 8 bits
    /// reversed.
    reversed: [u8; FRAME],
}

impl Stft {
    /// From the basis's 258 rows of 256: refused unless every value is
    /// within [`BASIS_TOLERANCE`] of the periodic Hann window's DFT (real
    /// rows `w[n] cos(2 pi k n / 256)`, imaginary rows minus the sine, `w[n]`
    /// = 0.5 - 0.5 cos(2 pi n / 256)). The window the FFT takes is the
    /// file's own: its first row.
    fn new(basis: &[f32]) -> Result<Self> {
        let window: [f64; FRAME] = std::array::from_fn(|n| f64::from(basis[n]));
        for k in 0..BINS {
            for n in 0..FRAME {
                let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / FRAME as f64).cos();
                let angle = 2.0 * std::f64::consts::PI * ((k * n) % FRAME) as f64 / FRAME as f64;
                let real = f64::from(basis[k * FRAME + n]) - hann * angle.cos();
                let imaginary = f64::from(basis[(BINS + k) * FRAME + n]) + hann * angle.sin();
                // Written so a NaN is refused too.
                if !(real.abs() <= BASIS_TOLERANCE && imaginary.abs() <= BASIS_TOLERANCE) {
                    return Err(format!(
                        "model.stft.forward_basis_buffer is not the Hann-windowed DFT at bin {k}, sample {n}"
                    )
                    .into());
                }
            }
        }
        Ok(Self {
            window,
            twiddles: std::array::from_fn(|m| {
                let angle = -2.0 * std::f64::consts::PI * m as f64 / FRAME as f64;
                (angle.cos(), angle.sin())
            }),
            reversed: std::array::from_fn(|n| (n as u8).reverse_bits()),
        })
    }

    /// The magnitudes of `frame`'s [`BINS`] bins under the window, into
    /// `out`: an iterative radix-2 FFT in f64 (`real` and `imaginary` its
    /// working rows).
    fn magnitudes(
        &self,
        frame: &[f32],
        real: &mut [f64; FRAME],
        imaginary: &mut [f64; FRAME],
        out: &mut [f32],
    ) {
        for (n, (sample, w)) in frame.iter().zip(&self.window).enumerate() {
            let at = usize::from(self.reversed[n]);
            real[at] = f64::from(*sample) * w;
            imaginary[at] = 0.0;
        }
        let mut half = 1;
        while half < FRAME {
            let step = FRAME / (2 * half);
            for start in (0..FRAME).step_by(2 * half) {
                for j in 0..half {
                    let (cos, sin) = self.twiddles[j * step];
                    let (a, b) = (start + j, start + j + half);
                    let turned_re = real[b] * cos - imaginary[b] * sin;
                    let turned_im = real[b] * sin + imaginary[b] * cos;
                    real[b] = real[a] - turned_re;
                    imaginary[b] = imaginary[a] - turned_im;
                    real[a] += turned_re;
                    imaginary[a] += turned_im;
                }
            }
            half *= 2;
        }
        for (bin, slot) in out[..BINS].iter_mut().enumerate() {
            *slot = (real[bin] * real[bin] + imaginary[bin] * imaginary[bin]).sqrt() as f32;
        }
    }
}

/// The network's numbers, read once from the pinned file; shared by any
/// number of detectors.
pub struct Net {
    stft: Stft,
    encoder: [Conv; 4],
    /// Each gate's `weight_ih` row then its `weight_hh` row: one row of
    /// 2 x [`HIDDEN`] against the features then the hidden state.
    lstm: Vec<f32>,
    /// `bias_ih` and `bias_hh`, each gate's summed.
    lstm_bias: Vec<f32>,
    out_weight: Vec<f32>,
    out_bias: f32,
}

impl Net {
    /// From the ONNX file's bytes (already checked against the pin by the
    /// caller): its initializers, each the name and shape [`WEIGHTS`] says.
    pub fn from_onnx(bytes: &[u8]) -> Result<Self> {
        use tract_onnx::prelude::Framework;
        let proto = tract_onnx::onnx().proto_model_for_read(&mut &bytes[..])?;
        let graph = proto.graph.ok_or("the model has no graph")?;
        let ops: Vec<&str> = graph
            .node
            .iter()
            .map(|node| node.op_type.as_str())
            .collect();
        check_graph(&ops)?;
        let mut found = HashMap::new();
        for tensor in &graph.initializer {
            // 1 is ONNX's FLOAT.
            if tensor.data_type != 1 {
                continue;
            }
            let values = if tensor.raw_data.is_empty() {
                tensor.float_data.clone()
            } else {
                tensor
                    .raw_data
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect()
            };
            let shape = tensor
                .dims
                .iter()
                .map(|d| usize::try_from(*d))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            found.insert(tensor.name.clone(), (shape, values));
        }
        Self::from_weights(&found)
    }

    /// From the initializers by name: each of [`WEIGHTS`], at its shape,
    /// with as many values as its shape holds, and the STFT basis the
    /// windowed DFT ([`BASIS_TOLERANCE`]).
    pub fn from_weights(found: &HashMap<String, (Vec<usize>, Vec<f32>)>) -> Result<Self> {
        let take = |name: &str| -> Result<&[f32]> {
            let (_, want) = WEIGHTS
                .iter()
                .find(|(known, _)| *known == name)
                .ok_or_else(|| format!("{name} is not one of the network's"))?;
            let (shape, values) = found
                .get(name)
                .ok_or_else(|| format!("the model has no {name}"))?;
            if shape.as_slice() != *want || values.len() != want.iter().product::<usize>() {
                return Err(format!(
                    "{name} is {shape:?} with {} values, not {want:?}",
                    values.len()
                )
                .into());
            }
            Ok(values)
        };
        let conv = |k: usize, outputs: usize, inputs: usize, stride: usize| -> Result<Conv> {
            Ok(Conv::new(
                take(&format!("model.encoder.{k}.reparam_conv.weight"))?,
                take(&format!("model.encoder.{k}.reparam_conv.bias"))?,
                outputs,
                inputs,
                stride,
            ))
        };
        let (weight_ih, weight_hh) = (
            take("model.decoder.rnn.weight_ih")?,
            take("model.decoder.rnn.weight_hh")?,
        );
        let mut lstm = Vec::with_capacity(GATES * 2 * HIDDEN);
        for gate in 0..GATES {
            lstm.extend_from_slice(&weight_ih[gate * HIDDEN..(gate + 1) * HIDDEN]);
            lstm.extend_from_slice(&weight_hh[gate * HIDDEN..(gate + 1) * HIDDEN]);
        }
        let lstm_bias = take("model.decoder.rnn.bias_ih")?
            .iter()
            .zip(take("model.decoder.rnn.bias_hh")?)
            .map(|(a, b)| a + b)
            .collect();
        Ok(Self {
            stft: Stft::new(take("model.stft.forward_basis_buffer")?)?,
            encoder: [
                conv(0, 128, BINS, 1)?,
                conv(1, 64, 128, 2)?,
                conv(2, 64, 64, 2)?,
                conv(3, 128, 64, 1)?,
            ],
            lstm,
            lstm_bias,
            out_weight: take("model.decoder.decoder.2.weight")?.to_vec(),
            out_bias: take("model.decoder.decoder.2.bias")?[0],
        })
    }

    /// One window: its speech probability, `state` (hidden then cell, as
    /// the ONNX's `state` input holds them) carried to the next window.
    pub fn step(&self, input: &[f32; INPUT], state: &mut State, work: &mut Work) -> f32 {
        // The input, reflected 64 samples to the right (the edge sample not
        // repeated), as the graph's Pad does.
        work.padded[..INPUT].copy_from_slice(input);
        for k in 0..PADDED - INPUT {
            work.padded[INPUT + k] = input[INPUT - 2 - k];
        }
        // The STFT's magnitudes, frame by frame, into the first layer's
        // input rows 1 to 4 (rows 0 and 5 stay zero: its padding).
        for t in 0..FRAMES {
            self.stft.magnitudes(
                &work.padded[t * HOP..t * HOP + FRAME],
                &mut work.real,
                &mut work.imaginary,
                &mut work.layer0[(t + 1) * BINS..(t + 2) * BINS],
            );
        }
        self.encoder[0].run::<{ OUT[0] }>(&work.layer0, &mut work.layer1, true);
        self.encoder[1].run::<{ OUT[1] }>(&work.layer1, &mut work.layer2, true);
        self.encoder[2].run::<{ OUT[2] }>(&work.layer2, &mut work.layer3, true);
        self.encoder[3].run::<{ OUT[3] }>(&work.layer3, &mut work.joined[..HIDDEN], false);
        // The LSTM cell on the first (only) frame: the features, then the
        // hidden state, against each gate's two rows as one.
        let (hidden, cell) = state.values.split_at_mut(HIDDEN);
        work.joined[HIDDEN..].copy_from_slice(hidden);
        // One gate's row at a time: its weights are one stream from memory.
        // Rows sharing their input read several streams at once, which the
        // lamp's small cores (Cortex-A55) do not fetch ahead: the LSTM took
        // 1.83 ms a window there four rows at a time in NEON, 1.93 four rows
        // at a time in the compiler's eight lanes (as this ran before), and
        // 0.36 one row at a time in the compiler's lanes (lamp-9e5f, 18 Dec
        // 07:00, lamp-vision-evals `data/silero-fast-20261217/stages-kit/`).
        let width = 2 * HIDDEN;
        for (gate, value) in work.gates.iter_mut().enumerate() {
            let [sum] = dots(&work.joined, [&self.lstm[gate * width..(gate + 1) * width]]);
            *value = sum + self.lstm_bias[gate];
        }
        for j in 0..HIDDEN {
            let input = sigmoid(work.gates[j]);
            let forget = sigmoid(work.gates[HIDDEN + j]);
            let candidate = work.gates[2 * HIDDEN + j].tanh();
            let output = sigmoid(work.gates[3 * HIDDEN + j]);
            cell[j] = forget * cell[j] + input * candidate;
            hidden[j] = output * cell[j].tanh();
        }
        // ReLU, the 1x1 convolution to one value, the sigmoid.
        let mut sum = 0.0;
        for (weight, value) in self.out_weight.iter().zip(hidden.iter()) {
            sum += weight * value.max(0.0);
        }
        sigmoid(sum + self.out_bias)
    }
}

/// Whether `ops`, a file's nodes' operations in order, are the pinned
/// graph's ([`GRAPH`]).
pub fn check_graph(ops: &[&str]) -> Result<()> {
    if ops.len() != GRAPH.len() {
        return Err(format!(
            "the model's graph has {} nodes, not the pinned {}",
            ops.len(),
            GRAPH.len()
        )
        .into());
    }
    match ops.iter().zip(GRAPH).position(|(op, want)| *op != want) {
        Some(at) => Err(format!(
            "the model's node {at} is {}, not the pinned graph's {}",
            ops[at], GRAPH[at]
        )
        .into()),
        None => Ok(()),
    }
}

/// The carried state: [`HIDDEN`] hidden values, then [`HIDDEN`] cell values.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub values: [f32; 2 * HIDDEN],
}

impl Default for State {
    fn default() -> Self {
        Self {
            values: [0.0; 2 * HIDDEN],
        }
    }
}

/// The buffers a window is worked in, made once: a window allocates nothing.
pub struct Work {
    padded: [f32; PADDED],
    /// The FFT's working rows.
    real: [f64; FRAME],
    imaginary: [f64; FRAME],
    /// Each layer's input, with a zero row before and after its frames.
    layer0: Vec<f32>,
    layer1: Vec<f32>,
    layer2: Vec<f32>,
    layer3: Vec<f32>,
    /// The LSTM's input: the encoder's features, then the hidden state.
    joined: Vec<f32>,
    gates: Vec<f32>,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            padded: [0.0; PADDED],
            real: [0.0; FRAME],
            imaginary: [0.0; FRAME],
            layer0: vec![0.0; (OUT[0] + 2) * BINS],
            layer1: vec![0.0; (OUT[0] + 2) * 128],
            layer2: vec![0.0; (OUT[1] + 2) * 64],
            layer3: vec![0.0; (OUT[2] + 2) * 64],
            joined: vec![0.0; 2 * HIDDEN],
            gates: vec![0.0; GATES],
        }
    }
}

fn sigmoid(value: f32) -> f32 {
    1.0 / (1.0 + (-value).exp())
}

/// `a * b + c`: one fused multiply-add on the lamp (aarch64 with its
/// floating point and NEON, as tract's own kernels), a multiply and an add
/// elsewhere, where a fused one could be a call into libm.
#[inline(always)]
fn madd(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        a * b + c
    }
}

/// The sum of the products of `shared` with each of `rows` (each as long):
/// `shared` is read once for all the rows, and each row once. On the lamp
/// (aarch64 with NEON) in its own vector instructions ([`dots_neon`]);
/// elsewhere eight lanes at a time, vectorised by the compiler
/// ([`dots_lanes`]). On the lamp the two give the same floats to the bit
/// (the same lanes and fused multiply-adds, summed in the same order; a
/// test holds them to it).
#[inline(always)]
fn dots<const R: usize>(shared: &[f32], rows: [&[f32]; R]) -> [f32; R] {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        dots_neon(shared, rows)
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        dots_lanes(shared, rows)
    }
}

/// [`dots`] on aarch64: four lanes in a register, two registers a row (so
/// an in-order core always has a multiply-add whose inputs are ready),
/// fused multiply-adds (FMLA, as tract's own kernels), then the rest one
/// at a time. The compiler's own vectorising of [`dots_lanes`] gave the
/// lamp's small cores (Cortex-A55) two-lane, de-interleaving loads, and the
/// network ran slower than tract there (18 Dec, the lamp's bench); these
/// instructions need `unsafe` only for their loads, which the length check
/// here keeps inside their slices. Panics unless every row is as long as
/// `shared`.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[allow(unsafe_code)]
#[inline(always)]
fn dots_neon<const R: usize>(shared: &[f32], rows: [&[f32]; R]) -> [f32; R] {
    use std::arch::aarch64::{vaddq_f32, vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};
    for row in &rows {
        assert_eq!(row.len(), shared.len());
    }
    let whole = shared.len() / 8 * 8;
    let mut sums = [0.0f32; R];
    // SAFETY: every load reads four floats from index `at` or `at + 4` with
    // `at + 8 <= whole <= shared.len()`, and each row is as long as `shared`
    // (asserted just above), so no load leaves its slice; the target has
    // NEON (this function is built only where `target_feature = "neon"`).
    unsafe {
        let mut low = [vdupq_n_f32(0.0); R];
        let mut high = [vdupq_n_f32(0.0); R];
        let mut at = 0;
        while at < whole {
            let x_low = vld1q_f32(shared.as_ptr().add(at));
            let x_high = vld1q_f32(shared.as_ptr().add(at + 4));
            for r in 0..R {
                let row = rows[r].as_ptr();
                low[r] = vfmaq_f32(low[r], x_low, vld1q_f32(row.add(at)));
                high[r] = vfmaq_f32(high[r], x_high, vld1q_f32(row.add(at + 4)));
            }
            at += 8;
        }
        for r in 0..R {
            sums[r] = vaddvq_f32(vaddq_f32(low[r], high[r]));
        }
    }
    for (sum, row) in sums.iter_mut().zip(rows) {
        for (x, y) in shared[whole..].iter().zip(&row[whole..]) {
            *sum = x.mul_add(*y, *sum);
        }
    }
    sums
}

/// [`dots`] elsewhere: eight lanes at a time (vectorised by the compiler),
/// then the lanes and the rest. Panics unless every row is as long as
/// `shared`.
#[cfg_attr(
    all(target_arch = "aarch64", target_feature = "neon"),
    allow(dead_code)
)]
#[inline(always)]
fn dots_lanes<const R: usize>(shared: &[f32], rows: [&[f32]; R]) -> [f32; R] {
    for row in &rows {
        assert_eq!(row.len(), shared.len());
    }
    let (chunks, rest) = shared.as_chunks::<8>();
    let split: [(&[[f32; 8]], &[f32]); R] = rows.map(|row| {
        let (row_chunks, row_rest) = row.as_chunks::<8>();
        (&row_chunks[..chunks.len()], row_rest)
    });
    let mut lanes = [[0.0f32; 8]; R];
    for (c, x) in chunks.iter().enumerate() {
        for (lane, (row_chunks, _)) in lanes.iter_mut().zip(&split) {
            for ((sum, a), b) in lane.iter_mut().zip(x).zip(&row_chunks[c]) {
                *sum = madd(*a, *b, *sum);
            }
        }
    }
    let mut sums = [0.0f32; R];
    for ((sum, lane), (_, row_rest)) in sums.iter_mut().zip(&lanes).zip(&split) {
        let mut total = ((lane[0] + lane[4]) + (lane[1] + lane[5]))
            + ((lane[2] + lane[6]) + (lane[3] + lane[7]));
        for (x, y) in rest.iter().zip(row_rest.iter()) {
            total = madd(*x, *y, total);
        }
        *sum = total;
    }
    sums
}

#[cfg(test)]
mod tests;
