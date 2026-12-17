"""Training pictures for YuNet in the dark, as the eyes' lifted look makes them (lampOS os/crates/eyes/src/dark.rs).

Sources, numbers only (no picture is written or viewed):
- WIDER FACE train (zip, read in place): a face is framed at a desk-like size in a 320x240 picture, then darkened on
  the GPU (`degrade`): linear light scaled to a target mean luma, a sensor's shot and read noise, quantised to bytes.
- DARK FACE train (JPEG copies of the 1080x720 PNGs), every image whose number is not a multiple of 4: real night
  photos with their own noise. Images 4, 8, 12, ... are held out and never read here.

Every picture is then lifted as the eyes lift a dark picture (`lift`): mean luma over the 320x240 the frame fills,
every second row and column, BT.601; gain min(110 / luma, 8); each value times the gain, rounded, held at 255. The
picture sits in the detector's 320x256 input with 16 black rows below, as `picture.rs` lays it out.
"""
import io
import math
import os
import random
import zipfile

import cv2
import numpy as np
import torch

cv2.setNumThreads(1)

W, H, FILLED_H = 320, 256, 240
LIFT_TO, MOST_GAIN, DARK_UNDER, LEAST_LUMA = 110.0, 8.0, 70.0, 1.0


def read_wider_gt(path):
    """wider_face_{train,val}_bbx_gt.txt -> [(image, [[x1, y1, x2, y2, invalid]...])]"""
    out = []
    lines = open(path).read().split("\n")
    i = 0
    while i < len(lines):
        name = lines[i].strip()
        if not name:
            i += 1
            continue
        n = int(lines[i + 1])
        boxes = []
        for k in range(max(n, 1)):
            v = [int(t) for t in lines[i + 2 + k].split()]
            if n and v[2] > 0 and v[3] > 0:
                boxes.append([v[0], v[1], v[0] + v[2], v[1] + v[3], v[7]])
        out.append((name, boxes))
        i += 2 + max(n, 1)
    return out


def read_darkface_labels(label_dir, held_out):
    """DARK FACE label/<n>.txt -> [(n, [[x1, y1, x2, y2, 0]...])], held_out(n) selecting which to keep."""
    out = []
    for f in sorted(os.listdir(label_dir), key=lambda s: int(s.split(".")[0])):
        n = int(f.split(".")[0])
        if not held_out(n):
            continue
        rows = open(os.path.join(label_dir, f)).read().split("\n")
        cnt = int(rows[0])
        boxes = []
        for r in rows[1:1 + cnt]:
            x1, y1, x2, y2 = [float(t) for t in r.split()]
            if x2 > x1 and y2 > y1:
                boxes.append([x1, y1, x2, y2, 0])
        out.append((n, boxes))
    return out


def frame_crop(img, boxes, rng, least_h=16.0, most_h=130.0, most_up=3.0, any_crop=0.08):
    """A 320x240 picture cut from img (HxWx3 u8) around one of its faces, so that face is t px tall with t
    log-uniform in [least_h, most_h] (enlarged at most most_up times), centred somewhere in the picture's middle.
    Returns (picture 240x320x3 u8, boxes Nx5 float in the picture's pixels, last column 1 = valid)."""
    ih, iw = img.shape[:2]
    usable = [b for b in boxes if b[3] - b[1] >= 6 and not b[4]]
    if usable and rng.random() > any_crop:
        b = usable[rng.randrange(len(usable))]
        fh = b[3] - b[1]
        t = math.exp(rng.uniform(math.log(least_h), math.log(most_h)))
        s = min(t / fh, most_up)
        cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
        px, py = rng.uniform(0.2, 0.8) * W, rng.uniform(0.25, 0.7) * FILLED_H
        x0, y0 = cx - px / s, cy - py / s
    else:
        s = rng.uniform(W / iw, max(W / iw, 1.0) * 1.5)
        x0 = rng.uniform(min(0, iw - W / s), max(0, iw - W / s))
        y0 = rng.uniform(min(0, ih - FILLED_H / s), max(0, ih - FILLED_H / s))
    m = np.array([[s, 0, -x0 * s], [0, s, -y0 * s]], dtype=np.float32)
    if s < 0.7:
        # Shrink with an area filter first, as a camera's own scaler would, then place.
        small = cv2.resize(img, (max(1, int(round(iw * s))), max(1, int(round(ih * s)))), interpolation=cv2.INTER_AREA)
        sx = small.shape[1] / iw
        sy = small.shape[0] / ih
        m2 = np.array([[s / sx, 0, -x0 * s], [0, s / sy, -y0 * s]], dtype=np.float32)
        pic = cv2.warpAffine(small, m2, (W, FILLED_H), flags=cv2.INTER_LINEAR, borderValue=0)
    else:
        pic = cv2.warpAffine(img, m, (W, FILLED_H), flags=cv2.INTER_LINEAR, borderValue=0)
    out = []
    for b in boxes:
        x1, y1, x2, y2 = (b[0] - x0) * s, (b[1] - y0) * s, (b[2] - x0) * s, (b[3] - y0) * s
        cx, cy = (x1 + x2) / 2, (y1 + y2) / 2
        if not (0 <= cx < W and 0 <= cy < FILLED_H):
            continue
        valid = 0 if b[4] else 1
        out.append([max(x1, -0.0), max(y1, 0.0), min(x2, W), min(y2, FILLED_H), valid])
    return pic, np.array(out, dtype=np.float32).reshape(-1, 5)


class Pictures(torch.utils.data.Dataset):
    """kind 'wider' (clean, darkened later on the GPU), 'coco' (COCO val2017 pictures with no person: negatives,
    darkened the same way) or 'dark' (real night photos)."""

    def __init__(self, kind, items, root, length, seed, pairs=2):
        self.kind, self.items, self.root, self.length, self.seed, self.pairs = kind, items, root, length, seed, pairs
        self.zip = None

    def __len__(self):
        return self.length

    def image(self, idx):
        name, boxes = self.items[idx]
        if self.kind == "wider":
            if self.zip is None:
                self.zip = zipfile.ZipFile(self.root)
            data = self.zip.read(f"WIDER_train/images/{name}")
        elif self.kind == "coco":
            if self.zip is None:
                self.zip = zipfile.ZipFile(self.root)
            data = self.zip.read(f"val2017/{name}")
        else:
            data = open(os.path.join(self.root, f"{name}.jpg"), "rb").read()
        img = cv2.imdecode(np.frombuffer(data, np.uint8), cv2.IMREAD_COLOR)
        return img, boxes

    def __getitem__(self, i):
        rng = random.Random(self.seed * 1_000_003 + i)
        img, boxes = self.image(rng.randrange(len(self.items)))
        pics, gts = [], []
        for _ in range(self.pairs):
            if self.kind in ("wider", "coco"):
                pic, gt = frame_crop(img, boxes, rng, least_h=16.0, most_h=140.0, most_up=2.5)
            else:
                pic, gt = frame_crop(img, boxes, rng, least_h=16.0, most_h=110.0, most_up=3.5)
            if rng.random() < 0.5:
                pic = pic[:, ::-1].copy()
                if len(gt):
                    gt[:, [0, 2]] = W - gt[:, [2, 0]]
            pics.append(pic)
            gts.append(gt)
        return pics, gts


def collate(batch):
    pics, gts = [], []
    for p, g in batch:
        pics += p
        gts += g
    canvas = np.zeros((len(pics), H, W, 3), np.uint8)
    for k, p in enumerate(pics):
        canvas[k, :FILLED_H] = p
    return torch.from_numpy(canvas), [torch.from_numpy(g) for g in gts]


# ---- on the GPU ---------------------------------------------------------------------------------------------------

def srgb_to_lin(x):
    return torch.where(x <= 0.04045, x / 12.92, ((x + 0.055) / 1.055) ** 2.4)


def lin_to_srgb(x):
    return torch.where(x <= 0.0031308, x * 12.92, 1.055 * torch.clamp(x, min=0.0031308) ** (1 / 2.4) - 0.055)


def luma_bgr(x):
    """x: B,3,H,W in BGR order -> B,H,W luma."""
    return 0.114 * x[:, 0] + 0.587 * x[:, 1] + 0.299 * x[:, 2]


def degrade(bgr_u8, gen, least_luma=1.5, most_luma=65.0, clean_share=0.2):
    """B,H,W,3 u8 (BGR, 240 filled rows) -> B,3,H,W float 0..255 darkened as a camera at its limit: linear light
    scaled to a mean luma log-uniform in [least_luma, most_luma], shot noise of a full scale NE electrons
    (log-uniform 150..6000) and read noise RN (0.5..4 e-), a colour cast, quantised to whole numbers. A share is
    left without added noise (the lamp's own camera measured near that)."""
    dev = bgr_u8.device
    b = bgr_u8.shape[0]
    x = bgr_u8.permute(0, 3, 1, 2).float()[:, :, :FILLED_H] / 255.0
    lin = srgb_to_lin(x)
    cast = torch.exp(torch.empty(b, 3, 1, 1, device=dev).uniform_(-0.15, 0.15, generator=gen))
    lin = lin * cast
    target = torch.exp(torch.empty(b, device=dev).uniform_(math.log(least_luma), math.log(most_luma), generator=gen))
    small = lin[:, :, ::4, ::4]
    lo = torch.full((b,), math.log(1e-4), device=dev)
    hi = torch.full((b,), math.log(4.0), device=dev)
    for _ in range(18):
        mid = (lo + hi) / 2
        y = luma_bgr(lin_to_srgb(torch.clamp(small * torch.exp(mid)[:, None, None, None], 0, 1))).mean(dim=(1, 2)) * 255
        lo = torch.where(y < target, mid, lo)
        hi = torch.where(y < target, hi, mid)
    k = torch.exp((lo + hi) / 2)[:, None, None, None]
    lin = lin * k
    ne = torch.exp(torch.empty(b, 1, 1, 1, device=dev).uniform_(math.log(150), math.log(6000), generator=gen))
    rn = torch.empty(b, 1, 1, 1, device=dev).uniform_(0.5, 4.0, generator=gen)
    noisy = (torch.rand(b, 1, 1, 1, device=dev, generator=gen) > clean_share).float()
    sd = torch.sqrt(torch.clamp(lin, min=0) / ne + (rn / ne) ** 2) * noisy
    # Some noise is shared by the three planes (the demosaic spreads one photosite to its neighbours).
    shared = torch.randn(lin.shape[0], 1, *lin.shape[2:], device=dev, generator=gen)
    own = torch.randn(lin.shape, device=dev, generator=gen)
    mix = torch.empty(b, 1, 1, 1, device=dev).uniform_(0.0, 0.7, generator=gen)
    lin = lin + sd * (torch.sqrt(1 - mix ** 2) * own + mix * shared)
    out = torch.floor(torch.clamp(lin_to_srgb(torch.clamp(lin, 0, 1)), 0, 1) * 255 + 0.5)
    full = torch.zeros(b, 3, H, W, device=dev)
    full[:, :, :FILLED_H] = out
    return full


def lift(x):
    """B,3,H,W float 0..255 (240 rows filled) -> the eyes' lifted picture, and each picture's luma."""
    sub = x[:, :, :FILLED_H:2, ::2]
    y = luma_bgr(sub).mean(dim=(1, 2))
    gain = torch.clamp(LIFT_TO / torch.clamp(y, min=LEAST_LUMA), max=MOST_GAIN)
    dark = ((y >= LEAST_LUMA) & (y < DARK_UNDER)).float()
    gain = dark * gain + (1 - dark)
    return torch.clamp(torch.floor(x * gain[:, None, None, None] + 0.5), max=255.0), y


def jpeg_some(x, rng, share=0.3, q=(70, 95)):
    """A share of the pictures through a JPEG round trip on the CPU (B,3,H,W float 0..255, BGR)."""
    idx = [i for i in range(x.shape[0]) if rng.random() < share]
    if not idx:
        return x
    cpu = x[idx].permute(0, 2, 3, 1).clamp(0, 255).byte().cpu().numpy()
    for j, i in enumerate(idx):
        ok, enc = cv2.imencode(".jpg", cpu[j, :FILLED_H], [cv2.IMWRITE_JPEG_QUALITY, rng.randint(*q)])
        dec = cv2.imdecode(enc, cv2.IMREAD_COLOR)
        x[i, :, :FILLED_H] = torch.from_numpy(dec).to(x.device).permute(2, 0, 1).float()
    return x
