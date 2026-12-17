"""Fine-tune YuNet 2023mar for the eyes' lifted look in the dark (numbers only; no picture is written or viewed).

  python -I train_dark.py --cut yunet_cut.onnx --wider WIDER_train.zip --wider-gt wider_face_train_bbx_gt.txt
      --dark-jpg DIR --dark-labels DIR --heldout-crops DIR --heldout-index index.jsonl --out DIR [--iters N] ...

The loss is YuNet's own kind (libfacedetection.train): SimOTA assigns cells to labelled faces (centre radius 2.5
strides, dynamic k from the top 10 IoUs, cost = BCE of sqrt(cls*obj) + 3 * -log IoU); objectness BCE on every
cell (cells inside a face too small or invalid to learn are left out), the face score BCE towards the IoU on the
assigned cells, GIoU on their boxes, and smooth L1 on their five marks where the float YuNet, given the same picture
before it was darkened, found that face (WIDER only; DARK FACE has no marks).
"""
import argparse
import json
import math
import os
import random
import sys
import time

import cv2
import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dark_data as dd  # noqa: E402
from yunet_torch import YuNet  # noqa: E402

STRIDES = (8, 16, 32)


def priors(device):
    pts, strides = [], []
    for s in STRIDES:
        cols, rows = dd.W // s, dd.H // s
        yy, xx = torch.meshgrid(torch.arange(rows), torch.arange(cols), indexing="ij")
        pts.append(torch.stack([xx.reshape(-1), yy.reshape(-1)], 1).float())
        strides.append(torch.full((rows * cols,), float(s)))
    return torch.cat(pts).to(device), torch.cat(strides).to(device)


def flatten(outs):
    """Twelve NCHW outputs -> cls (B,N), obj (B,N), box (B,N,4), kps (B,N,10)."""
    def cat(group, c):
        return torch.cat([o.reshape(o.shape[0], c, -1).permute(0, 2, 1) for o in group], 1)
    cls = cat(outs[0:3], 1)[..., 0]
    obj = cat(outs[3:6], 1)[..., 0]
    box = cat(outs[6:9], 4)
    kps = cat(outs[9:12], 10)
    return cls, obj, box, kps


def decode_boxes(box, pts, strides):
    s = strides[None, :, None]
    c = (pts[None] + box[..., :2]) * s
    wh = torch.exp(box[..., 2:4].clamp(max=8)) * s
    return torch.cat([c - wh / 2, c + wh / 2], -1)


def iou_matrix(a, b):
    """a (N,4), b (M,4) x1y1x2y2 -> (N,M)"""
    lt = torch.max(a[:, None, :2], b[None, :, :2])
    rb = torch.min(a[:, None, 2:], b[None, :, 2:])
    inter = (rb - lt).clamp(min=0).prod(-1)
    area_a = (a[:, 2:] - a[:, :2]).clamp(min=0).prod(-1)
    area_b = (b[:, 2:] - b[:, :2]).clamp(min=0).prod(-1)
    return inter / (area_a[:, None] + area_b[None] - inter + 1e-9)


def giou(a, b):
    lt = torch.max(a[:, :2], b[:, :2])
    rb = torch.min(a[:, 2:], b[:, 2:])
    inter = (rb - lt).clamp(min=0).prod(-1)
    union = (a[:, 2:] - a[:, :2]).clamp(min=0).prod(-1) + (b[:, 2:] - b[:, :2]).clamp(min=0).prod(-1) - inter
    iou = inter / (union + 1e-9)
    elt = torch.min(a[:, :2], b[:, :2])
    erb = torch.max(a[:, 2:], b[:, 2:])
    enclose = (erb - elt).clamp(min=0).prod(-1)
    return iou - (enclose - union) / (enclose + 1e-9)


@torch.no_grad()
def simota(cls_l, obj_l, boxes, gt, pts, strides, least_h):
    """One picture. gt: (M,5) with valid flag. Returns fg (N,) bool, matched gt index (N,), ignore (N,) bool."""
    n = cls_l.shape[0]
    fg = torch.zeros(n, dtype=torch.bool, device=cls_l.device)
    match = torch.full((n,), -1, dtype=torch.long, device=cls_l.device)
    ignore = torch.zeros(n, dtype=torch.bool, device=cls_l.device)
    if gt.shape[0] == 0:
        return fg, match, ignore
    centre = pts * strides[:, None]  # prior points, offset 0, as the decode's (col + dx) * stride
    learn = (gt[:, 4] > 0) & ((gt[:, 3] - gt[:, 1]) >= least_h)
    in_box_all = ((centre[:, None, 0] > gt[None, :, 0]) & (centre[:, None, 0] < gt[None, :, 2]) &
                  (centre[:, None, 1] > gt[None, :, 1]) & (centre[:, None, 1] < gt[None, :, 3]))
    # Cells inside a face that is not learned are neither face nor background.
    if (~learn).any():
        ignore = in_box_all[:, ~learn].any(1)
    g = gt[learn, :4]
    if g.shape[0] == 0:
        return fg, match, ignore
    gidx = torch.nonzero(learn)[:, 0]
    in_box = in_box_all[:, learn]
    gc = (g[:, :2] + g[:, 2:]) / 2
    r = 2.5 * strides[:, None]
    in_ctr = ((centre[:, None, 0] > gc[None, :, 0] - r) & (centre[:, None, 0] < gc[None, :, 0] + r) &
              (centre[:, None, 1] > gc[None, :, 1] - r) & (centre[:, None, 1] < gc[None, :, 1] + r))
    cand = (in_box | in_ctr).any(1)
    if not cand.any():
        return fg, match, ignore
    ci = torch.nonzero(cand)[:, 0]
    ious = iou_matrix(boxes[ci], g)
    p = torch.sqrt(torch.sigmoid(cls_l[ci]) * torch.sigmoid(obj_l[ci])).clamp(1e-6, 1 - 1e-6)
    cls_cost = -torch.log(p)[:, None].expand_as(ious)
    cost = cls_cost + 3.0 * -torch.log(ious + 1e-8) + 1e5 * (~(in_box[ci] & in_ctr[ci])).float()
    k = torch.clamp(torch.topk(ious, min(10, ious.shape[0]), dim=0).values.sum(0).int(), min=1)
    assign = torch.zeros_like(cost, dtype=torch.bool)
    for j in range(g.shape[0]):
        kk = int(min(k[j].item(), cost.shape[0]))
        idx = torch.topk(cost[:, j], kk, largest=False).indices
        assign[idx, j] = True
    multi = assign.sum(1) > 1
    if multi.any():
        best = cost[multi].argmin(1)
        assign[multi] = False
        assign[torch.nonzero(multi)[:, 0], best] = True
    rows = assign.any(1)
    fg[ci[rows]] = True
    match[ci[rows]] = gidx[assign[rows].float().argmax(1)]
    ignore = ignore & ~fg
    return fg, match, ignore


def teacher_marks(teacher, clean, gts, pts, strides):
    """For each picture's labelled faces, the five marks the float YuNet gives on the clean picture where it finds
    that face (IoU >= 0.45, score >= 0.5): (M,10) with NaN where none."""
    with torch.no_grad():
        cls, obj, box, kps = flatten(teacher(clean))
        score = torch.sqrt(cls.clamp(0, 1) * obj.clamp(0, 1))
        boxes = decode_boxes(box, pts, strides)
        s = strides[None, :, None]
        marks = (kps.reshape(*kps.shape[:2], 5, 2) + pts[None, :, None, :]) * strides[None, :, None, None]
    out = []
    for b, gt in enumerate(gts):
        m = torch.full((gt.shape[0], 10), float("nan"), device=clean.device)
        keep = score[b] >= 0.5
        if gt.shape[0] and keep.any():
            ious = iou_matrix(gt[:, :4], boxes[b][keep])
            best, j = ious.max(1)
            mk = marks[b][keep].reshape(-1, 10)
            ok = best >= 0.45
            m[ok] = mk[j[ok]]
        out.append(m)
    del s
    return out


def loss_fn(outs, gts, marks, pts, strides, least_h, neg_weight=None):
    cls_l, obj_l, box, kps = flatten(outs)
    boxes = decode_boxes(box, pts, strides)
    lo = lc = lb = lk = 0.0
    nfg, nk = 0, 0
    obj_t = torch.zeros_like(obj_l)
    obj_w = torch.ones_like(obj_l)
    if neg_weight is not None:
        obj_w = obj_w * neg_weight[:, None]
    for b, gt in enumerate(gts):
        fg, match, ignore = simota(cls_l[b].detach(), obj_l[b].detach(), boxes[b].detach(), gt, pts, strides, least_h)
        obj_t[b, fg] = 1.0
        obj_w[b, ignore] = 0.0
        if fg.any():
            g = gt[match[fg], :4]
            pb = boxes[b, fg]
            with torch.no_grad():
                iou = torch.diag(iou_matrix(pb, g)).clamp(0, 1)
            lc = lc + F.binary_cross_entropy_with_logits(cls_l[b, fg], iou, reduction="sum")
            lb = lb + (1 - giou(pb, g)).sum()
            nfg += int(fg.sum())
            if marks is not None:
                m = marks[b][match[fg]]
                okm = ~torch.isnan(m[:, 0])
                if okm.any():
                    st = strides[fg][okm][:, None]
                    target = m[okm].reshape(-1, 5, 2) / st[:, :, None] - pts[fg][okm][:, None, :]
                    pred = kps[b, fg][okm].reshape(-1, 5, 2)
                    lk = lk + F.smooth_l1_loss(pred, target, reduction="sum", beta=0.1) / 10
                    nk += int(okm.sum())
    lo = (F.binary_cross_entropy_with_logits(obj_l, obj_t, reduction="none") * obj_w).sum()
    nfg = max(nfg, 1)
    total = lo / nfg + lc / nfg + 5.0 * lb / nfg + (lk / max(nk, 1) if nk else 0.0)
    return total, {"obj": float(lo) / nfg, "cls": float(lc) / nfg, "box": float(lb) / nfg,
                   "kps": float(lk) / max(nk, 1) if nk else 0.0, "fg": nfg}


# ---- the held-out measure ------------------------------------------------------------------------------------------

def decode_np(cls, obj, box, kps, least=0.6):
    """faces.rs's decode, vectorised (one picture): [(score, x, y, w, h)] best first, NMS 0.3."""
    out = []
    i = 0
    for s in STRIDES:
        cols, rows = dd.W // s, dd.H // s
        n = cols * rows
        sc = np.sqrt(np.clip(cls[i:i + n], 0, 1) * np.clip(obj[i:i + n], 0, 1))
        for c in np.nonzero(sc >= least)[0]:
            col, row = c % cols, c // cols
            w, h = math.exp(min(box[i + c, 2], 30)) * s, math.exp(min(box[i + c, 3], 30)) * s
            x = (col + box[i + c, 0]) * s - w / 2
            y = (row + box[i + c, 1]) * s - h / 2
            cx, cy = x + w / 2, y + h / 2
            if 4 <= w <= dd.W and 4 <= h <= dd.H and 0 <= cx <= dd.W and 0 <= cy <= dd.H:
                out.append((float(sc[c]), x, y, w, h))
        i += n
    out.sort(key=lambda f: -f[0])
    kept = []
    for f in out:
        ok = True
        for k in kept:
            ix = max(0.0, min(f[1] + f[3], k[1] + k[3]) - max(f[1], k[1]))
            iy = max(0.0, min(f[2] + f[4], k[2] + k[4]) - max(f[2], k[2]))
            inter = ix * iy
            if inter / max(f[3] * f[4] + k[3] * k[4] - inter, 1e-6) > 0.3:
                ok = False
                break
        if ok:
            kept.append(f)
    return kept


def run_faces(model, x, least=0.6):
    with torch.no_grad():
        cls, obj, box, kps = flatten(model(x))
    cls, obj, box, kps = (t.float().cpu().numpy() for t in (cls, obj, box, kps))
    return [decode_np(cls[b], obj[b], box[b], kps[b], least) for b in range(x.shape[0])]


def found(faces, fb, least_h=0.0):
    x1, y1, x2, y2 = fb
    w, h = x2 - x1, y2 - y1
    for s, x, y, fw, fh in faces:
        if fh < least_h:
            continue
        cx, cy = x + fw / 2, y + fh / 2
        if s >= 0.6 and x1 - w / 2 <= cx <= x2 + w / 2 and y1 - h / 2 <= cy <= y2 + h / 2:
            return True
    return False


class Heldout:
    """DARK FACE's held-out crops (images whose number is a multiple of 4), as the eyes look: a plain look with
    the float YuNet, then, after a miss with no face at all in a dark picture, a lifted look (faces from 0.08 of
    the picture tall)."""

    def __init__(self, crops_dir, index, teacher, device, batch=128):
        rows = [json.loads(line) for line in open(index)]
        self.rows = [r for r in rows if int(r["image"].split(".")[0]) % 4 == 0]
        pics = np.zeros((len(self.rows), dd.H, dd.W, 3), np.uint8)
        for i, r in enumerate(self.rows):
            img = cv2.imdecode(np.fromfile(os.path.join(crops_dir, r["crop"]), np.uint8), cv2.IMREAD_COLOR)
            pics[i, :img.shape[0], :img.shape[1]] = img
        self.x = torch.from_numpy(pics).permute(0, 3, 1, 2).float()
        self.device, self.batch = device, batch
        self.plain = self.run(teacher, lifted=False)
        self.lifted_teacher = self.run(teacher, lifted=True)

    def run(self, model, lifted):
        out, lumas = [], []
        for i in range(0, self.x.shape[0], self.batch):
            x = self.x[i:i + self.batch].to(self.device)
            if lifted:
                x, y = dd.lift(x)
            else:
                _, y = dd.lift(x)
            out += run_faces(model, x)
            lumas += y.cpu().tolist()
        self.lumas = lumas
        return out

    def score(self, lifted_faces, bar=0.6):
        least_h = 0.08 * dd.FILLED_H
        n_after = n_plain = 0
        for r, plain, lifted, y in zip(self.rows, self.plain, lifted_faces, self.lumas):
            fb = r["face_in_crop"]
            p = found(plain, fb)
            n_plain += p
            dark = 1.0 <= y < 70.0
            kept = [f for f in lifted if f[0] >= bar]
            n_after += p or (dark and not any(f[0] >= 0.6 for f in plain) and found(kept, fb, least_h))
        return n_plain, n_after, len(self.rows)


class Negatives:
    """COCO val2017 pictures with no person held out of training (every fifth of the list), each cut once at
    random, darkened (dd.degrade, a fixed seed) and lifted: how many of them a model finds a face in that a
    lifted look would count (0.6, from 0.08 of the picture tall)."""

    def __init__(self, zip_path, names, device, seed=4242):
        rng = random.Random(seed)
        z = __import__("zipfile").ZipFile(zip_path)
        pics = np.zeros((len(names), dd.H, dd.W, 3), np.uint8)
        for i, name in enumerate(names):
            img = cv2.imdecode(np.frombuffer(z.read(f"val2017/{name}"), np.uint8), cv2.IMREAD_COLOR)
            pic, _ = dd.frame_crop(img, [], rng)
            pics[i, :dd.FILLED_H] = pic
        gen = torch.Generator(device=device)
        gen.manual_seed(seed)
        x = dd.degrade(torch.from_numpy(pics).to(device), gen)
        self.x, _ = dd.lift(x)
        self.n = len(names)

    def count(self, model, bs=128, bar=0.6):
        hits = 0
        for i in range(0, self.n, bs):
            for fs in run_faces(model, self.x[i:i + bs]):
                hits += any(f[0] >= bar and f[4] >= 0.08 * dd.FILLED_H for f in fs)
        return hits


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cut", required=True)
    ap.add_argument("--wider", required=True)
    ap.add_argument("--wider-gt", required=True)
    ap.add_argument("--dark-jpg", required=True)
    ap.add_argument("--dark-labels", required=True)
    ap.add_argument("--heldout-crops", required=True)
    ap.add_argument("--heldout-index", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--iters", type=int, default=12000)
    ap.add_argument("--batch", type=int, default=32, help="items a batch; each gives two pictures")
    ap.add_argument("--dark-share", type=float, default=0.45)
    ap.add_argument("--coco", default=None, help="COCO val2017.zip, read in place: pictures with no person")
    ap.add_argument("--coco-list", default=None, help="their file names, one a line")
    ap.add_argument("--coco-share", type=float, default=0.15)
    ap.add_argument("--neg-weight", type=float, default=1.0, help="obj loss weight on no-person pictures")
    ap.add_argument("--dark-min-luma", type=float, default=0.0,
                    help="a DARK FACE face whose lifted box's mean luma is under this is not learned (left out)")
    ap.add_argument("--lr", type=float, default=2e-3)
    ap.add_argument("--least-h", type=float, default=10.0)
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--dark-workers", type=int, default=1)
    ap.add_argument("--eval-every", type=int, default=1000)
    ap.add_argument("--seed", type=int, default=20261216)
    ap.add_argument("--init", default=None, help="start from these weights (a .pt state dict)")
    a = ap.parse_args()
    torch.set_num_threads(1)
    os.makedirs(a.out, exist_ok=True)
    dev = torch.device("cuda")
    torch.manual_seed(a.seed)
    random.seed(a.seed)
    model = YuNet(a.cut, logits=True).to(dev)
    if a.init:
        model.load_state_dict(torch.load(a.init, map_location=dev))
    teacher = YuNet(a.cut).to(dev).eval()
    pts, strides = priors(dev)
    wider = dd.read_wider_gt(a.wider_gt)
    wider = [w for w in wider if w[1]]
    dark = dd.read_darkface_labels(a.dark_labels, lambda n: n % 4 != 0)
    dark = [d for d in dark if os.path.exists(os.path.join(a.dark_jpg, f"{d[0]}.jpg"))]
    print(f"wider {len(wider)} images, dark face {len(dark)} images (held out: multiples of 4)", flush=True)
    n_dark = max(1, int(round(a.batch * a.dark_share)))
    n_coco = int(round(a.batch * a.coco_share)) if a.coco else 0
    n_wider = a.batch - n_dark - n_coco
    mk = lambda ds, bs, workers: iter(torch.utils.data.DataLoader(
        ds, batch_size=bs, shuffle=False, num_workers=workers, collate_fn=dd.collate, persistent_workers=True,
        prefetch_factor=4))
    wl = mk(dd.Pictures("wider", wider, a.wider, a.iters * n_wider + 64, a.seed), n_wider, a.workers)
    dl = mk(dd.Pictures("dark", dark, a.dark_jpg, a.iters * n_dark + 64, a.seed + 1), n_dark, a.dark_workers)
    cl = None
    if n_coco:
        names = open(a.coco_list).read().split()
        coco = [(name, []) for i, name in enumerate(names) if i % 5]
        print(f"coco {len(coco)} pictures with no person, {n_coco} a batch", flush=True)
        cl = mk(dd.Pictures("coco", coco, a.coco, a.iters * n_coco + 64, a.seed + 2), n_coco, 1)
    held = Heldout(a.heldout_crops, a.heldout_index, teacher, dev)
    p0, a0, n0 = held.score(held.lifted_teacher)
    print(f"held out: plain {p0}/{n0}, with the lift (float YuNet) {a0}/{n0}", flush=True)
    neg = None
    if a.coco:
        names = open(a.coco_list).read().split()
        neg = Negatives(a.coco, [name for i, name in enumerate(names) if i % 5 == 0], dev)
        print(f"held-out negatives: float YuNet finds a face in {neg.count(teacher)}/{neg.n}", flush=True)
    decay = [p for k, p in model.params.items() if p.dim() > 1]
    no_decay = [p for k, p in model.params.items() if p.dim() <= 1]
    opt = torch.optim.AdamW([{"params": decay, "weight_decay": 5e-4}, {"params": no_decay, "weight_decay": 0}],
                            lr=a.lr)
    warm = 300
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda it: min(1.0, (it + 1) / warm) * (0.02 + 0.98 * 0.5 * (1 + math.cos(math.pi * min(it, a.iters) / a.iters))))
    gen = torch.Generator(device=dev)
    gen.manual_seed(a.seed)
    rng = random.Random(a.seed)
    log = open(os.path.join(a.out, "train.log"), "a")
    best = -1
    t0 = time.time()
    for it in range(a.iters):
        wx, wg = next(wl)
        dx, dg = next(dl)
        if cl is not None:
            cx, cg = next(cl)
            wx = torch.cat([wx, cx])
            wg = wg + cg
        wx, dx = wx.to(dev, non_blocking=True), dx.to(dev, non_blocking=True)
        clean = wx.permute(0, 3, 1, 2).float()
        marks = teacher_marks(teacher, clean, [g.to(dev) for g in wg], pts, strides)
        xw = dd.degrade(wx, gen)
        xw = dd.jpeg_some(xw, rng, share=0.3)
        xd = dx.permute(0, 3, 1, 2).float()
        xd = dd.jpeg_some(xd, rng, share=0.15)
        x = torch.cat([xw, xd])
        x, _ = dd.lift(x)
        dg = [g.to(dev) for g in dg]
        if a.dark_min_luma > 0:
            # A labelled face still black after the lift is left out: nothing in the picture to learn it from.
            base = xw.shape[0]
            for k, g in enumerate(dg):
                for j in range(g.shape[0]):
                    x1, y1, x2, y2 = (int(round(float(v))) for v in g[j, :4])
                    region = x[base + k, :, max(y1, 0):max(y2, y1 + 1), max(x1, 0):max(x2, x1 + 1)]
                    if region.numel() and float(dd.luma_bgr(region[None]).mean()) < a.dark_min_luma:
                        g[j, 4] = 0
        gts = [g.to(dev) for g in wg] + dg
        mks = marks + [torch.full((g.shape[0], 10), float("nan"), device=dev) for g in dg]
        model.train()
        outs = model(x)
        neg_w = torch.ones(len(gts), device=dev)
        if cl is not None and a.neg_weight != 1.0:
            neg_w[n_wider * 2:len(wg)] = a.neg_weight
        loss, parts = loss_fn(outs, gts, mks, pts, strides, a.least_h, neg_w)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(model.parameters(), 10.0)
        opt.step()
        sched.step()
        if it % 100 == 0:
            line = (f"it {it} loss {float(loss):.4f} " + " ".join(f"{k} {v:.4f}" if isinstance(v, float) else f"{k} {v}"
                                                                for k, v in parts.items())
                    + f" lr {sched.get_last_lr()[0]:.2e} {time.time() - t0:.0f}s")
            print(line, flush=True)
            log.write(line + "\n")
            log.flush()
        if (it + 1) % a.eval_every == 0 or it + 1 == a.iters:
            model.eval()
            sig = YuNet(a.cut).to(dev).eval()
            sig.load_state_dict(model.state_dict())
            got = held.run(sig, lifted=True)
            _, after, n = held.score(got)
            line = f"eval it {it + 1}: held out found {after}/{n} (plain {p0}, float lift {a0})"
            if neg is not None:
                line += f"; negatives with a face {neg.count(sig)}/{neg.n}"
                line += "; by bar " + " ".join(
                    f"{bar}:{held.score(got, bar)[1]}/{neg.count(sig, bar=bar)}" for bar in (0.7, 0.75, 0.8))
            print(line, flush=True)
            log.write(line + "\n")
            log.flush()
            torch.save(model.state_dict(), os.path.join(a.out, f"it{it + 1}.pt"))
            if after > best:
                best = after
                torch.save(model.state_dict(), os.path.join(a.out, "best.pt"))
    torch.save(model.state_dict(), os.path.join(a.out, "last.pt"))


if __name__ == "__main__":
    main()
