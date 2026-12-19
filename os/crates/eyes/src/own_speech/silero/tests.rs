use super::*;

/// Numbers in [-scale, scale), the same every run.
fn made(count: usize, seed: u64, scale: f32) -> Vec<f32> {
    let mut x = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (0..count)
        .map(|_| {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * scale
        })
        .collect()
}

/// The periodic Hann window's 256-point DFT as the file's basis holds it:
/// 129 rows of `w[n] cos(2 pi k n / 256)`, then 129 of minus the sine.
fn windowed_dft() -> Vec<f32> {
    let n = FRAME as f64;
    let window = |j: usize| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * j as f64 / n).cos();
    let mut basis = vec![0.0f32; 2 * BINS * FRAME];
    for k in 0..BINS {
        for j in 0..FRAME {
            let angle = 2.0 * std::f64::consts::PI * (k * j) as f64 / n;
            basis[k * FRAME + j] = (window(j) * angle.cos()) as f32;
            basis[(BINS + k) * FRAME + j] = (-window(j) * angle.sin()) as f32;
        }
    }
    basis
}

/// Every initializer [`WEIGHTS`] names, at its shape: the STFT's basis the
/// windowed DFT, as the pinned file's is; the rest made up and small.
fn made_weights() -> HashMap<String, (Vec<usize>, Vec<f32>)> {
    WEIGHTS
        .iter()
        .enumerate()
        .map(|(k, (name, shape))| {
            let count = shape.iter().product();
            let values = if k == 0 {
                windowed_dft()
            } else {
                made(count, k as u64 + 1, 0.15)
            };
            ((*name).to_owned(), (shape.to_vec(), values))
        })
        .collect()
}

/// The graph as the ONNX file writes it, node by node, in f64 and in its
/// own layouts (convolution weights output, input, tap): the reference the
/// network is held to.
struct Reference {
    w: HashMap<String, Vec<f64>>,
}

impl Reference {
    fn new(found: &HashMap<String, (Vec<usize>, Vec<f32>)>) -> Self {
        Self {
            w: found
                .iter()
                .map(|(name, (_, values))| {
                    (name.clone(), values.iter().map(|v| f64::from(*v)).collect())
                })
                .collect(),
        }
    }

    fn get(&self, name: &str) -> &[f64] {
        &self.w[name]
    }

    /// Conv1d, kernel 3, padding 1, then ReLU: `x` is channels by frames.
    fn conv(&self, k: usize, x: &[Vec<f64>], outputs: usize, stride: usize) -> Vec<Vec<f64>> {
        let weight = self.get(&format!("model.encoder.{k}.reparam_conv.weight"));
        let bias = self.get(&format!("model.encoder.{k}.reparam_conv.bias"));
        let (inputs, frames) = (x.len(), x[0].len());
        let out_frames = (frames + 2 - 3) / stride + 1;
        (0..outputs)
            .map(|o| {
                (0..out_frames)
                    .map(|t| {
                        let mut sum = bias[o];
                        for (i, row) in x.iter().enumerate() {
                            for tap in 0..3 {
                                let at = (t * stride + tap) as isize - 1;
                                if at >= 0 && (at as usize) < frames {
                                    sum += weight[(o * inputs + i) * 3 + tap] * row[at as usize];
                                }
                            }
                        }
                        sum.max(0.0)
                    })
                    .collect()
            })
            .collect()
    }

    fn step(&self, input: &[f64], hidden: &mut [f64], cell: &mut [f64]) -> f64 {
        let n = input.len();
        // Pad: reflect, 64 on the right.
        let mut padded = input.to_vec();
        for k in 1..=64 {
            padded.push(input[n - 1 - k]);
        }
        let basis = self.get("model.stft.forward_basis_buffer");
        let frames = (padded.len() - 256) / 128 + 1;
        let spectrum: Vec<Vec<f64>> = (0..258)
            .map(|row| {
                (0..frames)
                    .map(|t| {
                        (0..256)
                            .map(|j| basis[row * 256 + j] * padded[t * 128 + j])
                            .sum()
                    })
                    .collect()
            })
            .collect();
        let magnitude: Vec<Vec<f64>> = (0..129)
            .map(|bin| {
                (0..frames)
                    .map(|t| (spectrum[bin][t].powi(2) + spectrum[129 + bin][t].powi(2)).sqrt())
                    .collect()
            })
            .collect();
        let x = self.conv(0, &magnitude, 128, 1);
        let x = self.conv(1, &x, 64, 2);
        let x = self.conv(2, &x, 64, 2);
        let x = self.conv(3, &x, 128, 1);
        let features: Vec<f64> = x.iter().map(|row| row[0]).collect();
        let (wih, whh) = (
            self.get("model.decoder.rnn.weight_ih"),
            self.get("model.decoder.rnn.weight_hh"),
        );
        let (bih, bhh) = (
            self.get("model.decoder.rnn.bias_ih"),
            self.get("model.decoder.rnn.bias_hh"),
        );
        let gates: Vec<f64> = (0..512)
            .map(|g| {
                let recurrent: f64 =
                    (0..128).map(|i| whh[g * 128 + i] * hidden[i]).sum::<f64>() + bhh[g];
                let input: f64 = (0..128)
                    .map(|i| wih[g * 128 + i] * features[i])
                    .sum::<f64>()
                    + bih[g];
                recurrent + input
            })
            .collect();
        let sigmoid = |v: f64| 1.0 / (1.0 + (-v).exp());
        for j in 0..128 {
            let c = sigmoid(gates[128 + j]) * cell[j] + sigmoid(gates[j]) * gates[256 + j].tanh();
            cell[j] = c;
            hidden[j] = sigmoid(gates[384 + j]) * c.tanh();
        }
        let weight = self.get("model.decoder.decoder.2.weight");
        let bias = self.get("model.decoder.decoder.2.bias")[0];
        sigmoid(
            (0..128)
                .map(|j| weight[j] * hidden[j].max(0.0))
                .sum::<f64>()
                + bias,
        )
    }
}

/// The network, made from made-up weights, gives the graph's own
/// arithmetic (in f64, node by node) window after window with the state
/// carried: its reordered weights, padding, strides and gates are the
/// graph's.
#[test]
fn the_network_computes_the_graph_window_after_window() {
    let found = made_weights();
    let net = Net::from_weights(&found).unwrap();
    let reference = Reference::new(&found);
    let signal = made(INPUT + 40 * 512, 99, 0.6);
    let (mut state, mut work) = (State::default(), Work::default());
    let (mut hidden, mut cell) = (vec![0.0f64; HIDDEN], vec![0.0f64; HIDDEN]);
    let mut probabilities = Vec::new();
    for k in 0..40 {
        let input: &[f32; INPUT] = signal[k * 512..k * 512 + INPUT].try_into().unwrap();
        let got = net.step(input, &mut state, &mut work);
        let as_f64: Vec<f64> = input.iter().map(|v| f64::from(*v)).collect();
        let want = reference.step(&as_f64, &mut hidden, &mut cell);
        assert!(
            (f64::from(got) - want).abs() < 1e-5,
            "window {k}: {got} against {want}"
        );
        for j in 0..HIDDEN {
            assert!(
                (f64::from(state.values[j]) - hidden[j]).abs() < 1e-4,
                "window {k} hidden {j}"
            );
            assert!(
                (f64::from(state.values[HIDDEN + j]) - cell[j]).abs() < 1e-4,
                "window {k} cell {j}"
            );
        }
        probabilities.push(got);
    }
    // Made-up weights still move the probability window to window.
    let spread = probabilities.iter().copied().fold(f32::MIN, f32::max)
        - probabilities.iter().copied().fold(f32::MAX, f32::min);
    assert!(spread > 1e-3, "{probabilities:?}");
}

/// A window's result depends on the state it is given: a fresh state is a
/// fresh start, so the same window after a reset reads as the first did.
#[test]
fn a_fresh_state_reads_a_window_as_the_first_did() {
    let net = Net::from_weights(&made_weights()).unwrap();
    let signal = made(INPUT + 512, 7, 0.5);
    let first: &[f32; INPUT] = signal[..INPUT].try_into().unwrap();
    let second: &[f32; INPUT] = signal[512..512 + INPUT].try_into().unwrap();
    let (mut state, mut work) = (State::default(), Work::default());
    let a = net.step(first, &mut state, &mut work);
    let b = net.step(second, &mut state, &mut work);
    assert_ne!(state, State::default());
    let mut fresh = State::default();
    assert_eq!(net.step(first, &mut fresh, &mut work), a);
    assert_ne!(a, b);
}

/// An ONNX file as the loader reads it (protobuf, ONNX's own encoding): a
/// graph of nodes with these operations and these float initializers, and
/// nothing else the loader doesn't read.
fn onnx_file(ops: &[&str], weights: &HashMap<String, (Vec<usize>, Vec<f32>)>) -> Vec<u8> {
    fn varint(mut value: u64, out: &mut Vec<u8>) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }
    // A length-delimited field: its tag, its length, its bytes.
    fn field(tag: u64, bytes: &[u8], out: &mut Vec<u8>) {
        varint(tag << 3 | 2, out);
        varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }
    let mut graph = Vec::new();
    for op in ops {
        // NodeProto's op_type (4), as GraphProto's node (1).
        let mut node = Vec::new();
        field(4, op.as_bytes(), &mut node);
        field(1, &node, &mut graph);
    }
    let mut names: Vec<&String> = weights.keys().collect();
    names.sort();
    for name in names {
        let (shape, values) = &weights[name];
        // TensorProto's dims (1), data_type (2: FLOAT is 1), name (8) and
        // raw_data (9), as GraphProto's initializer (5).
        let mut tensor = Vec::new();
        for dim in shape {
            varint(1 << 3, &mut tensor);
            varint(*dim as u64, &mut tensor);
        }
        varint(2 << 3, &mut tensor);
        varint(1, &mut tensor);
        field(8, name.as_bytes(), &mut tensor);
        let raw: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        field(9, &raw, &mut tensor);
        field(5, &tensor, &mut graph);
    }
    // ModelProto's graph (7).
    let mut model = Vec::new();
    field(7, &graph, &mut model);
    model
}

/// The load path itself refuses a file whose graph is not the pinned one,
/// however good its weights, before a weight is read: one operation
/// changed, a node fewer. The pinned graph with the same weights loads, and
/// reads a window as the network made from those weights does.
#[test]
fn a_file_whose_graph_is_not_the_pinned_one_is_refused_at_load() {
    let weights = made_weights();
    let net = Net::from_onnx(&onnx_file(&GRAPH, &weights)).expect("the pinned graph");
    let signal = made(INPUT, 9, 0.5);
    let window: &[f32; INPUT] = signal[..].try_into().unwrap();
    let mut work = Work::default();
    assert_eq!(
        net.step(window, &mut State::default(), &mut work),
        Net::from_weights(&weights)
            .unwrap()
            .step(window, &mut State::default(), &mut work)
    );
    let mut changed = GRAPH;
    changed[40] = "Sigmoid";
    let error = Net::from_onnx(&onnx_file(&changed, &weights))
        .err()
        .expect("a changed graph loaded")
        .to_string();
    assert!(
        error.contains("node 40 is Sigmoid, not the pinned graph's Relu"),
        "{error}"
    );
    let error = Net::from_onnx(&onnx_file(&GRAPH[..83], &weights))
        .err()
        .expect("a graph a node short loaded")
        .to_string();
    assert!(error.contains("83 nodes, not the pinned 84"), "{error}");
    // Refused for its graph before its weights: none here at all.
    let error = Net::from_onnx(&onnx_file(&changed, &HashMap::new()))
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("node 40 is Sigmoid"), "{error}");
}

/// Only the network's initializers, each at its shape with all its values,
/// are taken; a missing one, another shape or a short one is refused.
#[test]
fn a_model_missing_or_misshaping_a_weight_is_refused() {
    let found = made_weights();
    assert!(Net::from_weights(&found).is_ok());
    let mut missing = found.clone();
    missing.remove("model.decoder.rnn.weight_hh");
    let error = Net::from_weights(&missing).err().unwrap().to_string();
    assert!(error.contains("no model.decoder.rnn.weight_hh"), "{error}");
    let mut reshaped = found.clone();
    reshaped.insert(
        "model.encoder.1.reparam_conv.bias".into(),
        (vec![32, 2], vec![0.0; 64]),
    );
    let error = Net::from_weights(&reshaped).err().unwrap().to_string();
    assert!(
        error.contains("model.encoder.1.reparam_conv.bias"),
        "{error}"
    );
    let mut short = found;
    short.insert("model.decoder.decoder.2.bias".into(), (vec![1], Vec::new()));
    let error = Net::from_weights(&short).err().unwrap().to_string();
    assert!(error.contains("model.decoder.decoder.2.bias"), "{error}");
}

/// A frame's FFT magnitudes are the basis's, row by row in f64, to the
/// float's rounding: on made-up frames, a tone and silence.
#[test]
fn the_fft_gives_the_basis_magnitudes() {
    let basis = windowed_dft();
    let stft = Stft::new(&basis).unwrap();
    let (mut real, mut imaginary) = ([0.0f64; FRAME], [0.0f64; FRAME]);
    let tone: Vec<f32> = (0..FRAME)
        .map(|j| (0.8 * (2.0 * std::f64::consts::PI * 17.25 * j as f64 / 256.0).sin()) as f32)
        .collect();
    for frame in [
        made(FRAME, 11, 1.0),
        made(FRAME, 12, 0.001),
        tone,
        vec![0.0; FRAME],
    ] {
        let mut out = vec![0.0f32; BINS];
        stft.magnitudes(&frame, &mut real, &mut imaginary, &mut out);
        let scale = frame
            .iter()
            .map(|v| f64::from(v.abs()))
            .sum::<f64>()
            .max(1e-9);
        for (bin, got) in out.iter().enumerate() {
            let part = |row: usize| -> f64 {
                (0..FRAME)
                    .map(|j| f64::from(basis[row * FRAME + j]) * f64::from(frame[j]))
                    .sum()
            };
            let want = part(bin).hypot(part(BINS + bin));
            assert!(
                (f64::from(*got) - want).abs() <= 1e-6 * scale,
                "bin {bin}: {got} against {want}"
            );
        }
    }
}

/// The basis must be the windowed DFT: a value off by more than
/// [`BASIS_TOLERANCE`], in a real or an imaginary row, is refused; one off
/// by less (the file's own rounding) is taken.
#[test]
fn a_basis_that_is_not_the_windowed_dft_is_refused() {
    let name = "model.stft.forward_basis_buffer";
    for (at, by, taken) in [
        (5 * FRAME + 9, 1e-4f32, false),
        ((BINS + 40) * FRAME + 200, -1e-4, false),
        (77, 5e-7, true),
    ] {
        let mut found = made_weights();
        found.get_mut(name).unwrap().1[at] += by;
        match Net::from_weights(&found) {
            Ok(_) => assert!(taken, "{at} off by {by} taken"),
            Err(error) => {
                assert!(!taken, "{at} off by {by} refused: {error}");
                assert!(
                    error.to_string().contains("not the Hann-windowed DFT"),
                    "{error}"
                );
            }
        }
    }
    // A NaN anywhere in it is refused, in a real row or an imaginary one.
    for at in [3 * FRAME + 17, (BINS + 7) * FRAME + 100] {
        let mut found = made_weights();
        found.get_mut(name).unwrap().1[at] = f32::NAN;
        let error = Net::from_weights(&found).err().unwrap().to_string();
        assert!(error.contains("not the Hann-windowed DFT"), "{error}");
    }
    // Another window (none at all) is refused too.
    let mut found = made_weights();
    let plain: Vec<f32> = (0..2 * BINS * FRAME)
        .map(|at| {
            let (row, j) = (at / FRAME, at % FRAME);
            let k = row % BINS;
            let angle = 2.0 * std::f64::consts::PI * (k * j) as f64 / FRAME as f64;
            (if row < BINS {
                angle.cos()
            } else {
                -angle.sin()
            }) as f32
        })
        .collect();
    found.get_mut(name).unwrap().1 = plain;
    assert!(Net::from_weights(&found).is_err());
}

/// Each sum of products is every product's sum, at any length, for one,
/// two and four rows sharing their input: through [`dots`] (on aarch64 its
/// vector instructions) and through the compiler's eight lanes.
#[test]
fn the_sums_of_products_take_every_product() {
    for n in (0..40).chain([129, 256]) {
        let shared = made(n, 3, 1.0);
        let rows: Vec<Vec<f32>> = (0..4).map(|r| made(n, 4 + r, 1.0)).collect();
        let want: Vec<f64> = rows
            .iter()
            .map(|row| {
                shared
                    .iter()
                    .zip(row)
                    .map(|(x, y)| f64::from(*x) * f64::from(*y))
                    .sum()
            })
            .collect();
        let close =
            |got: f32, want: f64| (f64::from(got) - want).abs() < 1e-5 * (n as f64).max(1.0);
        type Dots1 = fn(&[f32], [&[f32]; 1]) -> [f32; 1];
        type Dots2 = fn(&[f32], [&[f32]; 2]) -> [f32; 2];
        type Dots4 = fn(&[f32], [&[f32]; 4]) -> [f32; 4];
        let ways: [(&str, Dots1, Dots2, Dots4); 2] = [
            ("dots", dots::<1>, dots::<2>, dots::<4>),
            ("lanes", dots_lanes::<1>, dots_lanes::<2>, dots_lanes::<4>),
        ];
        for (way, one, two, four) in ways {
            let [got] = one(&shared, [&rows[0]]);
            assert!(close(got, want[0]), "{way}, length {n}");
            let got = two(&shared, [&rows[0], &rows[1]]);
            assert!(
                close(got[0], want[0]) && close(got[1], want[1]),
                "{way}, length {n}"
            );
            let got = four(&shared, [&rows[0], &rows[1], &rows[2], &rows[3]]);
            for (r, (got, want)) in got.iter().zip(&want).enumerate() {
                assert!(close(*got, *want), "{way}, length {n}, row {r}");
            }
        }
    }
}

/// On the lamp (aarch64 with NEON) the vector instructions give the
/// compiler's eight lanes' floats to the bit: the same lanes, the same fused
/// multiply-adds, summed in the same order; lengths 0 to 599, at three
/// scales, one, two and four rows.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[test]
fn on_the_lamp_the_vector_sums_are_the_lanes_to_the_bit() {
    for (k, scale) in [1e-3f32, 1.0, 1e3].into_iter().enumerate() {
        for n in 0..600 {
            let shared = made(n, 11 + k as u64, scale);
            let rows: Vec<Vec<f32>> = (0..4).map(|r| made(n, 20 + r, scale)).collect();
            let bits = |sums: &[f32]| sums.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert_eq!(
                bits(&dots(&shared, [&rows[0]])),
                bits(&dots_lanes(&shared, [&rows[0]])),
                "one row, length {n}, scale {scale}"
            );
            assert_eq!(
                bits(&dots(&shared, [&rows[0], &rows[1]])),
                bits(&dots_lanes(&shared, [&rows[0], &rows[1]])),
                "two rows, length {n}, scale {scale}"
            );
            let four = [&rows[0][..], &rows[1], &rows[2], &rows[3]];
            assert_eq!(
                bits(&dots(&shared, four)),
                bits(&dots_lanes(&shared, four)),
                "four rows, length {n}, scale {scale}"
            );
        }
    }
}

/// A row shorter or longer than the shared input is refused before any
/// load, whichever way the sums are taken.
#[test]
fn rows_of_another_length_are_refused() {
    let shared = made(17, 1, 1.0);
    for n in [16, 18] {
        let row = made(n, 2, 1.0);
        assert!(std::panic::catch_unwind(|| dots(&shared, [&row])).is_err());
        assert!(std::panic::catch_unwind(|| dots_lanes(&shared, [&shared, &row])).is_err());
    }
}

/// The pinned graph's nodes are taken; a file whose graph has another
/// operation anywhere, or a node more or fewer, is refused, whatever its
/// weights.
#[test]
fn a_graph_other_than_the_pinned_ones_is_refused() {
    assert!(check_graph(&GRAPH).is_ok());
    let mut changed = GRAPH;
    changed[40] = "Sigmoid";
    let error = check_graph(&changed).err().unwrap().to_string();
    assert!(
        error.contains("node 40 is Sigmoid, not the pinned graph's Relu"),
        "{error}"
    );
    let error = check_graph(&GRAPH[..83]).err().unwrap().to_string();
    assert!(error.contains("83 nodes, not the pinned 84"), "{error}");
    let mut longer = GRAPH.to_vec();
    longer.push("Relu");
    assert!(check_graph(&longer).is_err());
    assert!(check_graph(&[]).is_err());
}
