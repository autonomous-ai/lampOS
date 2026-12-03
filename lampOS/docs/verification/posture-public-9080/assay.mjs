import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

// Offline only. All inputs and outputs stay under this scratch directory.
export const root = path.dirname(fileURLToPath(import.meta.url));
const primary = ['TUP', 'TLF', 'TLB'];
const upper = ['TUP', 'TLF', 'TLB', 'TLL', 'TLR'];
const lower = ['LAP', 'LWA', 'LCS', 'LCR', 'LCL', 'LLR', 'LLL'];
const jointsUsed = ['left_shoulder', 'right_shoulder', 'left_hip', 'right_hip'];
const radToDeg = 180 / Math.PI;
export const hash = (b, algorithm = 'sha256') => crypto.createHash(algorithm).update(b).digest('hex');
const zeros = keys => Object.fromEntries(keys.map(k => [k, 0]));
const mean = xs => xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null;
export function quantile(xs, q) {
  if (!xs.length) return null;
  const sorted = [...xs].sort((a, b) => a - b);
  const at = (sorted.length - 1) * q;
  const lo = Math.floor(at);
  return sorted[lo] + (sorted[Math.ceil(at)] - sorted[lo]) * (at - lo);
}
const median = xs => quantile(xs, 0.5);
const summary = xs => ({ n: xs.length, min: quantile(xs, 0), p05: quantile(xs, 0.05), q1: quantile(xs, 0.25), median: median(xs), q3: quantile(xs, 0.75), p95: quantile(xs, 0.95), max: quantile(xs, 1) });

export function parseCSV(text) {
  // This preserved file has scalar unquoted fields; refuse other CSV dialects.
  assert(!text.includes('"'), 'Unexpected quoted CSV: parser must be reviewed');
  const lines = text.trimEnd().split(/\r?\n/);
  const header = lines.shift().split(',');
  assert.equal(new Set(header).size, header.length, 'Duplicate columns');
  assert.deepEqual(header.slice(0, 3), ['subject', 'upperbody_label', 'lowerbody_label']);
  assert.equal(header.length, 102, 'Changed input schema');
  const coordinates = header.slice(3);
  assert(coordinates.every(c => /^[a-z_]+_[xyz]$/.test(c)));
  const rows = lines.map((line, i) => {
    const fields = line.split(',');
    assert.equal(fields.length, header.length, `Width mismatch at data row ${i + 1}`);
    const [subject, upperLabel, lowerLabel] = fields;
    assert(/^\d+$/.test(subject));
    assert(upper.includes(upperLabel), `Unknown upper label ${upperLabel}`);
    assert(lower.includes(lowerLabel), `Unknown lower label ${lowerLabel}`);
    const xyz = Object.fromEntries(coordinates.map((key, j) => [key, fields[j + 3].trim() === '' ? NaN : Number(fields[j + 3])]));
    return { row: i + 1, subject, upper: upperLabel, lower: lowerLabel, xyz };
  });
  return { header, coordinates, rows };
}

export function loadInputs() {
  const dataBytes = fs.readFileSync(path.join(root, 'inputs/data.csv'));
  const protocolBytes = fs.readFileSync(path.join(root, 'protocol.json'));
  const protocol = JSON.parse(protocolBytes);
  const metadataBytes = fs.readFileSync(path.join(root, 'inputs/zenodo-record.json'));
  const record = JSON.parse(metadataBytes);
  assert.equal(hash(dataBytes), protocol.input_sha256, 'Input SHA256 changed');
  assert.equal(hash(dataBytes, 'md5'), protocol.input_md5, 'Input MD5 changed');
  assert.equal(record.metadata.license.id, 'cc-by-4.0');
  assert.equal(record.metadata.access_right, 'open');
  assert.equal(record.files.length, 1);
  assert.equal(record.files[0].key, 'data.csv');
  assert.equal(record.files[0].size, dataBytes.length);
  assert.equal(record.files[0].checksum, `md5:${hash(dataBytes, 'md5')}`);
  const parsed = parseCSV(dataBytes.toString('utf8'));
  assert.equal(parsed.rows.length, 4794);
  const ids = [...new Set(parsed.rows.map(r => r.subject))];
  const ranked = [...ids].sort((a, b) => hash(protocol.split.seed + a).localeCompare(hash(protocol.split.seed + b)));
  assert.deepEqual(ranked.slice(0, 7), protocol.split.train);
  assert.deepEqual(ranked.slice(7, 10), protocol.split.development);
  assert.deepEqual(ranked.slice(10), protocol.split.test);
  return { ...parsed, protocol, record, provenance: {
    data_sha256: hash(dataBytes), data_md5: hash(dataBytes, 'md5'), bytes: dataBytes.length,
    protocol_sha256: hash(protocolBytes), metadata_sha256: hash(metadataBytes),
    assay_sha256: hash(fs.readFileSync(fileURLToPath(import.meta.url)))
  } };
}

export function partition(subject, protocol) {
  const found = ['train', 'development', 'test'].filter(p => protocol.split[p].includes(subject));
  assert.equal(found.length, 1, `Invalid split membership: ${subject}`);
  return found[0];
}

export function feature(row) {
  if (!jointsUsed.every(j => ['x', 'y', 'z'].every(a => Number.isFinite(row.xyz[`${j}_${a}`])))) return null;
  const mid = (a, b, axis) => (row.xyz[`${a}_${axis}`] + row.xyz[`${b}_${axis}`]) / 2;
  const v = Object.fromEntries(['x', 'y', 'z'].map(a => [a, mid('left_shoulder', 'right_shoulder', a) - mid('left_hip', 'right_hip', a)]));
  const length = Math.hypot(v.x, v.y, v.z);
  if (!(length > 1e-9) || !(-v.y > 0)) return null;
  return { raw_theta: Math.atan2(-v.z, -v.y) * radToDeg, image_plane_theta: Math.atan2(v.x, -v.y) * radToDeg, length, v };
}

export function classifyDelta(delta, threshold, unsigned = false) {
  if (!Number.isFinite(delta)) return 'unknown';
  if (unsigned) return Math.abs(delta) > threshold ? 'TLF' : 'TUP';
  if (delta > threshold) return 'TLF';
  if (delta < -threshold) return 'TLB';
  return 'TUP';
}

export function predict(row, model, unsigned = false) {
  const f = feature(row);
  return f ? classifyDelta(model.sign * f.raw_theta - model.reference_degrees, model.threshold_degrees, unsigned) : 'unknown';
}

function classMedians(rows, ids, label) {
  return ids.map(subject => {
    const values = rows.filter(r => r.subject === subject && r.upper === label).map(feature).filter(Boolean).map(f => f.raw_theta);
    assert(values.length, `No valid ${label} rows for fitting subject ${subject}`);
    return { subject, n: values.length, median_raw_theta: median(values) };
  });
}

export function metrics(rows, model, unsigned = false) {
  const selected = rows.filter(r => primary.includes(r.upper));
  const confusion = Object.fromEntries(primary.map(c => [c, zeros([...primary, 'unknown'])]));
  for (const row of selected) confusion[row.upper][predict(row, model, unsigned)]++;
  const byClass = Object.fromEntries(primary.map(c => {
    const n = Object.values(confusion[c]).reduce((a, b) => a + b, 0);
    return [c, { n, correct: confusion[c][c], errors: n - confusion[c][c], recall: n ? confusion[c][c] / n : null }];
  }));
  const n = selected.length;
  const correct = primary.reduce((s, c) => s + confusion[c][c], 0);
  const known = selected.filter(r => predict(r, model, unsigned) !== 'unknown').length;
  const bySubject = [...new Set(selected.map(r => r.subject))].sort((a, b) => +a - +b).map(subject => {
    const subset = selected.filter(r => r.subject === subject);
    const classAccuracy = Object.fromEntries(primary.map(c => {
      const samples = subset.filter(r => r.upper === c);
      return [c, samples.length ? samples.filter(r => predict(r, model, unsigned) === c).length / samples.length : null];
    }));
    return { subject, n: subset.length, accuracy: subset.filter(r => predict(r, model, unsigned) === r.upper).length / subset.length, class_accuracy: classAccuracy, balanced_accuracy: mean(Object.values(classAccuracy).filter(v => v !== null)) };
  });
  const truePositive = confusion.TLF.TLF;
  const falsePositive = confusion.TUP.TLF + confusion.TLB.TLF;
  return { n, correct, errors: n - correct, accuracy: n ? correct / n : null, numeric_computable: known,
    numeric_computability_rate: n ? known / n : null, confusion, by_class: byClass, by_subject: bySubject,
    participant_balanced_accuracy: mean(bySubject.map(p => p.balanced_accuracy)),
    participant_accuracy_range: summary(bySubject.map(p => p.accuracy)),
    forward_calls: { true_positive: truePositive, false_positive: falsePositive, precision: (truePositive + falsePositive) ? truePositive / (truePositive + falsePositive) : null, recall: byClass.TLF.recall },
    caution: 'Descriptive correlated-frame results on staged labels; no independent-frame intervals, exposure-time rates, or nudge-quality claim' };
}

export function fitModel(rows, protocol) {
  // No test coordinates or labels are accessed after the membership filter.
  const train = rows.filter(r => protocol.split.train.includes(r.subject));
  const dev = rows.filter(r => protocol.split.development.includes(r.subject));
  const forward = classMedians(train, protocol.split.train, 'TLF');
  const backward = classMedians(train, protocol.split.train, 'TLB');
  const diff = median(forward.map(x => x.median_raw_theta)) - median(backward.map(x => x.median_raw_theta));
  assert(diff !== 0, 'No training sign separation');
  const sign = Math.sign(diff);
  const upright = classMedians(train, protocol.split.train, 'TUP');
  const reference = median(upright.map(x => sign * x.median_raw_theta));
  const base = { sign, reference_degrees: reference };
  const candidates = protocol.feature.candidate_threshold_degrees.map(threshold => {
    const m = metrics(dev, { ...base, threshold_degrees: threshold });
    assert(m.by_subject.length === protocol.split.development.length);
    assert(m.by_subject.every(s => primary.every(c => s.class_accuracy[c] !== null)));
    return { threshold_degrees: threshold, participant_balanced_error: 1 - m.participant_balanced_accuracy, metrics: m };
  });
  const best = [...candidates].sort((a, b) => a.participant_balanced_error - b.participant_balanced_error || b.threshold_degrees - a.threshold_degrees)[0];
  return { ...base, threshold_degrees: best.threshold_degrees, train_subjects: protocol.split.train, development_subjects: protocol.split.development,
    train_upright_medians: upright, train_class_median_raw_theta: { TUP: median(upright.map(x => x.median_raw_theta)), TLF: median(forward.map(x => x.median_raw_theta)), TLB: median(backward.map(x => x.median_raw_theta)) },
    development_candidates: candidates,
    reference_type: 'Label-informed training population median; no automatic or test-person calibration' };
}

export function inventory(input) {
  const { rows, header, coordinates, protocol } = input;
  const nonfinite = zeros(coordinates);
  const seen = new Map();
  let duplicateExtra = 0;
  const crossing = [];
  const contradictions = [];
  for (const r of rows) {
    for (const c of coordinates) if (!Number.isFinite(r.xyz[c])) nonfinite[c]++;
    const key = hash(JSON.stringify(coordinates.map(c => r.xyz[c])));
    const old = seen.get(key);
    if (old) {
      duplicateExtra++;
      if (partition(old.subject, protocol) !== partition(r.subject, protocol)) crossing.push([old.row, r.row]);
      if (old.upper !== r.upper || old.lower !== r.lower) contradictions.push([old.row, r.row]);
    } else seen.set(key, r);
  }
  const ids = [...new Set(rows.map(r => r.subject))].sort((a, b) => +a - +b);
  const bySubject = ids.map(subject => {
    const sub = rows.filter(r => r.subject === subject);
    const uc = zeros(upper), lc = zeros(lower);
    for (const r of sub) { uc[r.upper]++; lc[r.lower]++; }
    return { subject, split: partition(subject, protocol), rows: sub.length, upper: uc, lower: lc,
      first_exported_row: sub[0].row, last_exported_row: sub.at(-1).row,
      contiguous_subject_block: sub.at(-1).row - sub[0].row + 1 === sub.length };
  });
  const labelCoverage = (labels, field) => Object.fromEntries(labels.map(c => [c, {
    rows: rows.filter(r => r[field] === c).length,
    participants: ids.filter(id => rows.some(r => r.subject === id && r[field] === c)),
    by_split: Object.fromEntries(['train', 'development', 'test'].map(p => [p, rows.filter(r => r[field] === c && partition(r.subject, protocol) === p).length]))
  } ]));
  const combinations = Object.fromEntries(upper.map(u => [u, Object.fromEntries(lower.map(l => [l, rows.filter(r => r.upper === u && r.lower === l).length]))]));
  return { rows: rows.length, participants: ids.length, participant_ids: ids, columns: header.length,
    coordinate_columns: coordinates.length, joints: coordinates.filter(c => c.endsWith('_x')).map(c => c.slice(0, -2)), header,
    provenance: input.provenance, documented_summary: { rows: 4800, joints: 11, input_dimensions: 33 },
    discrepancies: ['CSV contains 4794 rows, six fewer than the rounded/published 4800; cause unknown', 'CSV retains 33 joints / 99 coordinate columns; the paper describes reducing these to 11 joints / 33 classifier inputs'],
    by_subject: bySubject, upper: labelCoverage(upper, 'upper'), lower: labelCoverage(lower, 'lower'), combinations,
    quality: { nonfinite_coordinates: Object.fromEntries(Object.entries(nonfinite).filter(([, n]) => n > 0)), exact_coordinate_duplicate_extra_rows: duplicateExtra, unique_coordinate_vectors: seen.size, cross_partition_duplicate_row_pairs: crossing, conflicting_label_duplicate_row_pairs: contradictions },
    semantics: { participant: 'subject, numeric identifiers 1 through 13', session: null, timestamp: null, sampling_interval_seconds: null, exported_row_chronology: 'undocumented', camera_id: null, visibility: null, setup_upright_prefix: null,
      coordinates: 'Paper describes MediaPipe Pose Heavy World Landmarks, estimated metres around the hips. Raw CSV retains 33 joint triples. Physical depth accuracy and export preprocessing are unverified.',
      label_truth: 'Manual upper/lower posture categories, not independent metric geometry, contact truth, or medical judgments' },
    missing_target_annotations: ['settled sitting', 'setup calibration', 'slouch/spinal curvature', 'forward head', 'neck flexion', 'chin-on-hand/contact', 'relaxed support', 'standing', 'turned away', 'occlusion/visibility', 'camera motion', 'five-minute persistence'] };
}

function baselineDiagnostic(rows, model) {
  return [...new Set(rows.map(r => r.subject))].sort((a, b) => +a - +b).map(subject => {
    const samples = rows.filter(r => r.subject === subject);
    const prefix = samples.slice(0, 20);
    const classes = zeros(upper);
    prefix.forEach(r => classes[r.upper]++);
    const angles = prefix.map(feature).filter(Boolean).map(f => model.sign * f.raw_theta);
    const upright = samples.filter(r => r.upper === 'TUP').map(feature).filter(Boolean).map(f => model.sign * f.raw_theta);
    const uprightMedian = median(upright);
    return { subject, exported_prefix_rows: prefix.length, prefix_class_counts: classes,
      prefix_signed_theta_degrees: summary(angles), prefix_iqr_degrees: quantile(angles, 0.75) - quantile(angles, 0.25),
      label_informed_upright_median_degrees: uprightMedian,
      prefix_minus_label_informed_upright_degrees: median(angles) - uprightMedian,
      prefix_not_upright_rows: prefix.filter(r => r.upper !== 'TUP').length,
      purpose: 'Post-freeze diagnostic only, never a calibration input or temporal observation' };
  });
}

export function projectionDemo() {
  const a = 20 / radToDeg;
  const vectors = [-1, 1].map(sign => [0, -Math.cos(a), sign * Math.sin(a)]);
  return { synthetic: true, vectors_xyz: vectors, orthographic_xy: vectors.map(v => v.slice(0, 2)), signed_tilts_degrees: vectors.map(v => Math.atan2(-v[2], -v[1]) * radToDeg), meaning: 'These two ideal trunks have identical orthographic x/y and opposite depth tilts. This is not an evaluation of RGB, perspective geometry, learned depth, or the lamp pipeline.' };
}

export function evaluate(input, model) {
  const { rows, protocol } = input;
  const inv = inventory(input);
  const partitions = Object.fromEntries(['train', 'development', 'test'].map(p => [p, rows.filter(r => protocol.split[p].includes(r.subject))]));
  const classFeatures = list => Object.fromEntries(upper.map(c => [c, summary(list.filter(r => r.upper === c).map(feature).filter(Boolean).map(f => model.sign * f.raw_theta - model.reference_degrees))]));
  const challenge = (list, unsigned) => Object.fromEntries(upper.map(c => {
    const samples = list.filter(r => r.upper === c);
    const calls = zeros([...primary, 'unknown']);
    samples.forEach(r => calls[predict(r, model, unsigned)]++);
    return [c, { n: samples.length, calls, forward_call_rate: samples.length ? calls.TLF / samples.length : null }];
  }));
  const prefix = baselineDiagnostic(rows, model);
  const valid = rows.map(feature).filter(Boolean);
  const centers = rows.map(r => Math.max(...['x', 'y', 'z'].map(a => Math.abs((r.xyz[`left_hip_${a}`] + r.xyz[`right_hip_${a}`]) / 2)))).filter(Number.isFinite);
  return { study: '#9080 public MultiPosture phase 1', provenance: input.provenance, split: protocol.split, model,
    inventory: inv,
    signed_rule: Object.fromEntries(Object.entries(partitions).map(([p, r]) => [p, metrics(r, model)])),
    unsigned_ablation_test: metrics(partitions.test, model, true),
    heldout_all_class_calls: { signed: challenge(partitions.test, false), unsigned: challenge(partitions.test, true) },
    feature_delta_degrees: { all_descriptive_after_freeze: classFeatures(rows), test: classFeatures(partitions.test) },
    numeric_geometry: { computable_rows: valid.length, total_rows: rows.length, torso_length_source_units: summary(valid.map(f => f.length)), hip_midpoint_max_abs_source_units: summary(centers), visibility_coverage: null },
    baseline: { automatic_settled_sitting: 'not identifiable/evaluable as a temporal calibration task from this export', known_setup_step: 'not provided', frame_label_TUP_available: true,
      reason: 'No timestamps, session boundaries, settling labels, or separately verified initial upright samples. A stable geometry sample can represent a sustained forward or backward lean. Supervised frame classification does not validate enrollment.',
      first_20_exported_rows: prefix, prefix_non_upright_people: prefix.filter(p => p.prefix_not_upright_rows > 0).length,
      prefix_entirely_non_upright_people: prefix.filter(p => p.prefix_not_upright_rows === p.exported_prefix_rows).length,
      all_participant_label_informed_upright_medians_degrees: summary(prefix.map(p => p.label_informed_upright_median_degrees)),
      calibration_input_to_rule: 'Training participants only; held-out TUP labels are used solely for evaluation and this post-freeze diagnostic' },
    projection_demo: projectionDemo(),
    recommendation: 'STOP progression to product posture implementation/enabling from this evidence. CONTINUE only a separately scoped feasibility design that can independently verify upright enrollment, desk-view visibility, and support/head negatives.',
    owner_corrections: protocol.owner_corrections };
}

function writeJSON(file, value) { fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`); }

export function run(command = 'run', output = 'results') {
  const out = path.resolve(root, output);
  assert(out.startsWith(root + path.sep), 'Output must remain inside research scratch');
  fs.mkdirSync(out, { recursive: true });
  const input = loadInputs();
  const inv = inventory(input);
  assert.equal(inv.quality.cross_partition_duplicate_row_pairs.length, 0, 'Duplicate coordinates cross split; stop before fitting');
  if (['run', 'inventory'].includes(command)) writeJSON(path.join(out, 'inventory.json'), inv);
  if (['run', 'fit'].includes(command)) {
    const model = { ...fitModel(input.rows, input.protocol), provenance: input.provenance };
    writeJSON(path.join(out, 'model.json'), model);
    console.log(JSON.stringify({ stage: 'fit', sign: model.sign, reference_degrees: model.reference_degrees, threshold_degrees: model.threshold_degrees, output: path.join(out, 'model.json') }));
  }
  if (['run', 'evaluate'].includes(command)) {
    const modelBytes = fs.readFileSync(path.join(out, 'model.json'));
    const model = JSON.parse(modelBytes);
    assert.deepEqual(model.provenance, input.provenance, 'Model inputs or code changed since fit');
    const aggregate = evaluate(input, model);
    aggregate.model_sha256 = hash(modelBytes);
    writeJSON(path.join(out, 'aggregate.json'), aggregate);
    console.log(JSON.stringify({ stage: 'evaluate', test: aggregate.signed_rule.test, unsigned: aggregate.unsigned_ablation_test.forward_calls, baseline_prefix_non_upright_people: aggregate.baseline.prefix_non_upright_people }));
  }
  assert(['run', 'inventory', 'fit', 'evaluate'].includes(command), 'Unknown command');
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command = 'run', ...args] = process.argv.slice(2);
  assert(args.length === 0 || (args.length === 2 && args[0] === '--out'), 'Usage: node assay.mjs [inventory|fit|evaluate|run] [--out relative-scratch-directory]');
  run(command, args[1] || 'results');
}
