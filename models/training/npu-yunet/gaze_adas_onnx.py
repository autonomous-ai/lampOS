#!/usr/bin/env python3
"""Intel's gaze-estimation-adas-0002 (Open Model Zoo, Apache-2.0), OpenVINO IR -> ONNX, and the two graphs the NPU
conversion (convert_gaze_adas.sh) takes. Intel publishes the model only as IR (FP32 .xml + .bin); this rebuilds it
op for op in ONNX (opset 13), weights copied bit for bit from the .bin. Only the ops this IR uses are handled
(Parameter, Const, Multiply, Add, Convolution, ReLU, Concat, Reshape, Unsqueeze, Squeeze, StridedSlice, Result);
anything else stops the script. Reads the XML with the standard library; needs numpy, onnx and onnxruntime; run it
with `python -I` (the IR is downloaded data).

Writes to OUT_DIR:
- gaze-estimation-adas-0002.onnx   the IR as it is: left_eye_image, right_eye_image [1, 3, 60, 60] (B, G, R planes,
                                   0..255), head_pose_angles [1, 3] (yaw, pitch, roll, degrees) -> gaze_vector [1, 3].
- gaze_adas_3in.onnx               the whole network with the 2D detour taken out for ACUITY: the same two eye
                                   inputs, head_pose_angles as [1, 3, 1, 1] concatenated with the eye features in 4D
                                   (no Reshape, no Unsqueeze), and gaze_vector [1, 3, 1, 1] straight from the last
                                   1x1 convolution (the IR's StridedSlice/Squeeze chain is a no-op on it). Only Conv,
                                   Add, Mul, Relu and Concat are left.
- gaze_adas_eyes.onnx              one input, `eyes` [1, 3, 60, 120]: the left eye's 60x60 planes in columns 0-59 and
                                   the right eye's in 60-119 (B, G, R, 0..255), sliced apart in the graph; output the
                                   two towers' joint 512 features `eye_features` [1, 512, 1, 1] (the IR's tensor
                                   "122", before the head angles join). For lamp-npu as it is: vip.rs takes one input.
                                   Ops: Slice, Conv, Add, Mul, Relu, Concat.
- gaze_adas_one.onnx               the whole network on ONE input, for lamp-npu as it is with no weight on the CPU:
                                   `eyes_head` [1, 3, 60, 121], the two eyes' planes in columns 0-119 as `eyes` has
                                   them and, in column 120's top row, the head's yaw, pitch and roll as bytes (each
                                   angle in degrees plus 128, one per plane: B yaw, G pitch, R roll); the graph cuts
                                   the head out ([1, 3, 1, 1], less 128) where 3in takes its own input -> gaze_vector
                                   [1, 3, 1, 1]. Ops: Slice, Conv, Add, Mul, Relu, Concat.
- gaze_adas_tail.npz               the rest of the network for the CPU (float32): fc1 [320, 515] (+ b1), fc2 [80, 320]
                                   (+ b2), the folded batch norm (bn_scale, bn_shift [80]), fc3 [3, 80] (+ b3). With
                                   x = [eye_features, yaw, pitch, roll]: relu(fc1 x + b1) -> relu(fc2 . + b2) ->
                                   . * bn_scale + bn_shift -> fc3 . + b3 = gaze_vector.

Then checks, on random inputs: the three ONNX against each other (eyes + tail against the full graph), and, when
OpenVINO is installed, the full ONNX against the IR.

Usage: gaze_adas_onnx.py MODEL.xml MODEL.bin OUT_DIR
"""
import math
import os
import sys
import xml.etree.ElementTree as ET

import numpy as np
import onnx
import onnxruntime as ort
from onnx import TensorProto, helper, numpy_helper

xml_path, bin_path, out_dir = sys.argv[1:4]
os.makedirs(out_dir, exist_ok=True)
root = ET.parse(xml_path).getroot()
blob = open(bin_path, 'rb').read()
layers = {l.get('id'): l for l in root.find('layers')}
src = {(e.get('to-layer'), e.get('to-port')): (e.get('from-layer'), e.get('from-port')) for e in root.find('edges')}
DT = {'f32': np.float32, 'i64': np.int64, 'u64': np.uint64, 'i32': np.int32}


def ints(s):
    return [int(v) for v in s.replace(' ', '').split(',')] if s and s.strip() else []


def const(l):
    d = l.find('data'); dt = DT[d.get('element_type')]
    a = np.frombuffer(blob, dt, int(d.get('size')) // np.dtype(dt).itemsize, int(d.get('offset')))
    return a.reshape(ints(d.get('shape'))).copy()


def tname(lid):
    l = layers[lid]
    return l.get('name') if l.get('type') != 'Const' else f"const_{lid}_{l.get('name')}"


def inputs(lid):
    inp = layers[lid].find('input')
    return [src[(lid, p.get('id'))][0] for p in (inp if inp is not None else [])]


order, done = [], set()


def visit(lid):
    if lid in done:
        return
    for s in inputs(lid):
        visit(s)
    done.add(lid); order.append(lid)


for lid in layers:
    visit(lid)

nodes, inits, gin, gout = [], {}, [], []
for lid in order:
    l = layers[lid]; t = l.get('type'); d = l.find('data'); name = tname(lid)
    ins = [tname(s) for s in inputs(lid)]
    if t == 'Parameter':
        assert d.get('element_type') == 'f32'
        gin.append(helper.make_tensor_value_info(name, TensorProto.FLOAT, ints(d.get('shape'))))
    elif t == 'Const':
        a = const(l)
        inits[name] = a.astype(np.int64) if a.dtype == np.uint64 else a
    elif t in ('Multiply', 'Add'):
        assert d.get('auto_broadcast') == 'numpy'
        nodes.append(helper.make_node({'Multiply': 'Mul', 'Add': 'Add'}[t], ins, [name], name=name))
    elif t == 'Convolution':
        assert d.get('auto_pad') == 'explicit'
        nodes.append(helper.make_node('Conv', ins, [name], name=name, strides=ints(d.get('strides')),
                                      dilations=ints(d.get('dilations')),
                                      pads=ints(d.get('pads_begin')) + ints(d.get('pads_end'))))
    elif t == 'ReLU':
        nodes.append(helper.make_node('Relu', ins, [name], name=name))
    elif t == 'Concat':
        nodes.append(helper.make_node('Concat', ins, [name], name=name, axis=int(d.get('axis'))))
    elif t == 'Reshape':
        assert d.get('special_zero') == 'true'  # ONNX Reshape's 0 copies the dimension, as special_zero does
        nodes.append(helper.make_node('Reshape', ins, [name], name=name))
    elif t in ('Unsqueeze', 'Squeeze'):
        nodes.append(helper.make_node(t, ins, [name], name=name))
    elif t == 'StridedSlice':
        for m in ('new_axis_mask', 'shrink_axis_mask', 'ellipsis_mask'):
            assert not any(ints(d.get(m))), m
        b, e, s = (const(layers[x]) for x in inputs(lid)[1:])
        bm, em = ints(d.get('begin_mask')), ints(d.get('end_mask'))
        # opset1 StridedSlice: a mask value of 1 ignores that axis's begin (end) and takes the whole axis.
        b = [0 if (i < len(bm) and bm[i]) else int(b[i]) for i in range(len(b))]
        e = [np.iinfo(np.int64).max if (i < len(em) and em[i]) else int(e[i]) for i in range(len(e))]
        k = f'{name}_slice'
        for n, v in (('starts', b), ('ends', e), ('axes', list(range(len(b)))), ('steps', [int(x) for x in s])):
            inits[f'{k}_{n}'] = np.array(v, np.int64)
        nodes.append(helper.make_node('Slice', [ins[0]] + [f'{k}_{n}' for n in ('starts', 'ends', 'axes', 'steps')],
                                      [name], name=name))
    elif t == 'Result':
        prod = inputs(lid)[0]
        shp = [int(x.text) for x in layers[prod].find('output')[0].findall('dim')]
        gout.append(helper.make_tensor_value_info(tname(prod), TensorProto.FLOAT, shp))
    else:
        sys.exit(f'unhandled op {t} ({name})')


def save(nodes, gin, gout, path, graph_name):
    read = {i for n in nodes for i in n.input}
    g = helper.make_graph(nodes, graph_name, gin, gout,
                          [numpy_helper.from_array(v, k) for k, v in inits.items() if k in read])
    m = helper.make_model(g, opset_imports=[helper.make_opsetid('', 13)], producer_name='gaze_adas_onnx.py')
    m.ir_version = 7
    onnx.checker.check_model(m, full_check=True)
    onnx.save(m, path)
    print('wrote', path, len(nodes), 'nodes:', ', '.join(f'{o} {sum(n.op_type == o for n in nodes)}'
                                                          for o in sorted({n.op_type for n in nodes})))


full = os.path.join(out_dir, 'gaze-estimation-adas-0002.onnx')
save(nodes, gin, gout, full, 'gaze-estimation-adas-0002')

# The graph's named points (the IR's layer names): the eye towers end at "122" [1, 512, 1, 1]; "130" flattens it,
# "138" reshapes the head angles, "139" concatenates, "140"/"141" unsqueeze to [1, 515, 1, 1], the 1x1 convolutions
# "Multiply_2538" (fc1), "145" (fc2), the batch norm "Multiply_2545"/"147", "148" (fc3), then slices/squeezes.
by_out = {n.output[0]: n for n in nodes}
DETOUR = {'130', '138', '139', '140', '141', '149', '150', '151', 'gaze_vector'}
assert DETOUR <= set(by_out), 'the IR is not the one this script was written for'
core = [n for n in nodes if n.output[0] not in DETOUR]
for n in core:  # the last 1x1 convolution's bias Add gives the output itself
    if n.output[0] == '148':
        n.output[0] = 'gaze_vector'
three = core + [helper.make_node('Concat', ['122', 'head_pose_angles'], ['141'], name='141', axis=1)]


def topo(ns, given):
    have, out, left = set(given) | set(inits), [], list(ns)
    while left:
        for n in left:
            if all(i in have for i in n.input):
                out.append(n); have.update(n.output); left.remove(n); break
        else:
            sys.exit('graph has a cycle or a missing input')
    return out


three = topo(three, ['left_eye_image', 'right_eye_image', 'head_pose_angles'])
save(three, [g for g in gin if g.name in ('left_eye_image', 'right_eye_image')]
     + [helper.make_tensor_value_info('head_pose_angles', TensorProto.FLOAT, [1, 3, 1, 1])],
     [helper.make_tensor_value_info('gaze_vector', TensorProto.FLOAT, [1, 3, 1, 1])],
     os.path.join(out_dir, 'gaze_adas_3in.onnx'), 'gaze_adas_3in')

# One input for everything: the eyes in columns 0-119 (cut as `eyes` cuts them below), the head's angles as bytes in
# column 120's top row, one per plane; the graph takes 128 off and joins them to the eye features where 3in does.
one = [n for n in three if n.output[0] != '141']
for k, v in (('starts', [0, 120]), ('ends', [1, 121]), ('axes', [2, 3]), ('steps', [1, 1])):
    inits[f'head_cut_{k}'] = np.array(v, np.int64)
inits['head_bias'] = np.full((1, 1, 1, 1), -128.0, np.float32)
one += [helper.make_node('Slice', ['eyes_head'] + [f'head_cut_{k}' for k in ('starts', 'ends', 'axes', 'steps')],
                         ['head_bytes'], name='head_cut'),
        helper.make_node('Add', ['head_bytes', 'head_bias'], ['head_pose_angles'], name='head_less_128'),
        helper.make_node('Concat', ['122', 'head_pose_angles'], ['141'], name='141', axis=1)]
for side, (a, b) in (('left_eye_image', (0, 60)), ('right_eye_image', (60, 120))):
    for k, v in (('starts', [a]), ('ends', [b]), ('axes', [3]), ('steps', [1])):
        inits[f'{side}_one_{k}'] = np.array(v, np.int64)
    one.append(helper.make_node('Slice', ['eyes_head'] + [f'{side}_one_{k}' for k in ('starts', 'ends', 'axes', 'steps')],
                                [side], name=side + '_one'))
one = topo(one, ['eyes_head'])
save(one, [helper.make_tensor_value_info('eyes_head', TensorProto.FLOAT, [1, 3, 60, 121])],
     [helper.make_tensor_value_info('gaze_vector', TensorProto.FLOAT, [1, 3, 1, 1])],
     os.path.join(out_dir, 'gaze_adas_one.onnx'), 'gaze_adas_one')
for n in core:
    if n.output[0] == 'gaze_vector':
        n.output[0] = '148'

# Eyes only: everything that leads to "122", fed from one [1, 3, 60, 120] input sliced in two along the width.
need, stack = set(), ['122']
while stack:
    t = stack.pop()
    if t in by_out and t not in need:
        need.add(t); stack.extend(by_out[t].input)
eyes_nodes = [n for n in nodes if n.output[0] in need]
for side, (a, b) in (('left_eye_image', (0, 60)), ('right_eye_image', (60, 120))):
    for k, v in (('starts', [a]), ('ends', [b]), ('axes', [3]), ('steps', [1])):
        inits[f'{side}_cut_{k}'] = np.array(v, np.int64)
    eyes_nodes.append(helper.make_node('Slice', ['eyes'] + [f'{side}_cut_{k}' for k in ('starts', 'ends', 'axes', 'steps')],
                                       [side], name=side + '_cut'))
eyes_nodes = topo(eyes_nodes, ['eyes'])
for n in eyes_nodes:  # the towers' last bias Add gives the output itself
    if n.output[0] == '122':
        n.output[0] = 'eye_features'
save(eyes_nodes, [helper.make_tensor_value_info('eyes', TensorProto.FLOAT, [1, 3, 60, 120])],
     [helper.make_tensor_value_info('eye_features', TensorProto.FLOAT, [1, 512, 1, 1])],
     os.path.join(out_dir, 'gaze_adas_eyes.onnx'), 'gaze_adas_eyes')


def weight(node_out, i):
    return inits[by_out[node_out].input[i]]


tail = dict(fc1=weight('Multiply_2538', 1)[:, :, 0, 0], b1=weight('143', 1).reshape(-1),
            fc2=weight('145/WithoutBiases', 1)[:, :, 0, 0], b2=weight('145', 1).reshape(-1),
            bn_scale=weight('Multiply_2545', 1).reshape(-1), bn_shift=weight('147', 1).reshape(-1),
            fc3=weight('148/WithoutBiases', 1)[:, :, 0, 0], b3=weight('148', 1).reshape(-1))
assert by_out['143'].input[0] == 'Multiply_2538' and by_out['146'].op_type == 'Relu' and by_out['144'].op_type == 'Relu'
np.savez(os.path.join(out_dir, 'gaze_adas_tail.npz'), **{k: v.astype(np.float32) for k, v in tail.items()})
print('wrote', os.path.join(out_dir, 'gaze_adas_tail.npz'), {k: list(v.shape) for k, v in tail.items()})


def run_tail(feat, hp, t=tail):
    x = np.concatenate([feat.reshape(-1), hp.reshape(-1)]).astype(np.float64)
    x = np.maximum(t['fc1'] @ x + t['b1'], 0)
    x = np.maximum(t['fc2'] @ x + t['b2'], 0)
    x = x * t['bn_scale'] + t['bn_shift']
    return t['fc3'] @ x + t['b3']


# Checks on random inputs (eye planes as whole numbers 0..255, smoothed half the time; head angles in +-45 degrees).
S = {k: ort.InferenceSession(os.path.join(out_dir, f), providers=['CPUExecutionProvider'])
     for k, f in (('full', 'gaze-estimation-adas-0002.onnx'), ('3in', 'gaze_adas_3in.onnx'), ('eyes', 'gaze_adas_eyes.onnx'),
                  ('one', 'gaze_adas_one.onnx'))}
try:
    import openvino as ov
    c = ov.Core().compile_model(xml_path, 'CPU', {'INFERENCE_PRECISION_HINT': 'f32'})
    ir = c.create_infer_request()
except ImportError:
    ir = None


def one_input(feed):
    """`eyes_head` from the three inputs: the eyes side by side, then column 120 with the angles + 128, whole degrees."""
    x = np.zeros((1, 3, 60, 121), np.float32)
    x[:, :, :, :60], x[:, :, :, 60:120] = feed['left_eye_image'], feed['right_eye_image']
    x[0, :, 0, 120] = np.clip(np.round(feed['head_pose_angles'].reshape(-1)) + 128, 0, 255)
    return x


rng = np.random.default_rng(20261216)
worst = {'3in': 0.0, 'eyes+tail': 0.0, 'one': 0.0, 'IR': 0.0}
worst_deg = dict(worst)
for i in range(100):
    feed = dict(left_eye_image=rng.integers(0, 256, (1, 3, 60, 60)).astype(np.float32),
                right_eye_image=rng.integers(0, 256, (1, 3, 60, 60)).astype(np.float32),
                head_pose_angles=rng.uniform(-45, 45, (1, 3)).astype(np.float32))
    if i % 2:
        for k in ('left_eye_image', 'right_eye_image'):
            x = feed[k]
            feed[k] = np.round((x + np.roll(x, 1, 2) + np.roll(x, 1, 3) + np.roll(x, (1, 1), (2, 3))) / 4 * 0.6 + 40).astype(np.float32)
    ref = S['full'].run(None, feed)[0][0].astype(np.float64)
    got = {'3in': S['3in'].run(None, dict(feed, head_pose_angles=feed['head_pose_angles'].reshape(1, 3, 1, 1)))[0].reshape(-1),
           'eyes+tail': run_tail(S['eyes'].run(None, {'eyes': np.concatenate([feed['left_eye_image'], feed['right_eye_image']], 3)})[0],
                                 feed['head_pose_angles']),
           # `one` carries the angles as whole degrees: compare it with the full graph fed the same whole degrees.
           'one': S['one'].run(None, {'eyes_head': one_input(feed)})[0].reshape(-1)
                  - S['full'].run(None, dict(feed, head_pose_angles=np.round(feed['head_pose_angles'])))[0][0] + ref}
    if ir is not None:
        got['IR'] = ir.infer(feed)[c.output(0)][0]
    for k, v in got.items():
        worst[k] = max(worst[k], float(np.abs(v - ref).max()))
        v = np.asarray(v, np.float64); cosv = float(np.dot(v, ref) / np.linalg.norm(v) / np.linalg.norm(ref))
        worst_deg[k] = max(worst_deg[k], math.degrees(math.acos(min(1.0, cosv))))
for k in worst:
    if k == 'IR' and ir is None:
        print('check against the IR: skipped (no openvino)')
        continue
    print(f'check {k} vs the full ONNX, 100 random inputs: max abs diff {worst[k]:.3g}, max angle {worst_deg[k]:.3g} deg')
