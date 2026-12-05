"""How an NPU print agrees with the CPU's, judged as the eyes judge prints:
likeness to kept prints and the side of each identity bar it lands on.

`agreement(rows)` takes one row per check: its label fields, the CPU's
print, the NPU's print and the kept people ({name: [prints]}), and gives
the summary and every flip.
"""
import numpy as np

import sface_common as sc


def pct(values, q):
    return float(np.percentile(values, q)) if len(values) else float("nan")


def agreement(rows, bands=((0, 10), (10, 12), (12, 16), (16, 1e9))):
    same, per_print, per_person, flips = [], [], [], []
    by_band = {}
    for r in rows:
        cpu, npu = r["cpu"], r["npu"]
        s = float(np.dot(cpu, npu))
        same.append(s)
        band = next((f"{lo:g}-{hi:g} px" if hi < 1e8 else f">={lo:g} px") for lo, hi in bands
                    if lo <= (r.get("eye_px") or 0) < hi)
        b = by_band.setdefault(band, {"same": [], "delta": []})
        b["same"].append(s)
        for name, kept in r["people"].items():
            cpu_each = [float(np.dot(k, cpu)) for k in kept]
            npu_each = [float(np.dot(k, npu)) for k in kept]
            per_print += [abs(a - b2) for a, b2 in zip(cpu_each, npu_each)]
            a, n = max(cpu_each), max(npu_each)
            per_person.append(abs(a - n))
            b["delta"].append(abs(a - n))
            for label, bar in sc.BARS.items():
                if (a >= bar) != (n >= bar):
                    flips.append({**{k: r[k] for k in r if k not in ("cpu", "npu", "people")},
                                  "person": name, "bar": bar, "bar_label": label,
                                  "cpu": round(a, 4), "npu": round(n, 4),
                                  "cpu_margin": round(a - bar, 4), "npu_margin": round(n - bar, 4)})
    near = {}
    for r in rows:
        for name, kept in r["people"].items():
            a = max(float(np.dot(k, r["cpu"])) for k in kept)
            for label, bar in sc.BARS.items():
                if abs(a - bar) < 0.02:
                    near[bar] = near.get(bar, 0) + 1
    summary = {
        "checks": len(rows),
        "same_crop_cosine": {"p1": pct(same, 1), "p5": pct(same, 5), "p50": pct(same, 50),
                             "min": float(min(same)) if same else None,
                             "under_0.99": int(sum(1 for s in same if s < 0.99))},
        "likeness_delta_per_kept_print": {"n": len(per_print), "p50": pct(per_print, 50), "p99": pct(per_print, 99),
                                          "max": float(max(per_print)) if per_print else None},
        "likeness_delta_per_person": {"n": len(per_person), "p50": pct(per_person, 50), "p99": pct(per_person, 99),
                                      "max": float(max(per_person)) if per_person else None},
        "checks_within_0.02_of_a_bar_cpu": {f"{k:g}": v for k, v in sorted(near.items())},
        "flips": len(flips),
        "by_eye_band": {k: {"checks": len(v["same"]), "same_p5": pct(v["same"], 5), "same_min": float(min(v["same"])),
                            "delta_p99": pct(v["delta"], 99), "delta_max": float(max(v["delta"])) if v["delta"] else None}
                        for k, v in sorted(by_band.items())},
    }
    return summary, flips


def lines(title, summary, flips, most=40):
    s = summary
    out = [f"### {title}", "",
           f"- checks: {s['checks']}",
           f"- same crop, cosine(NPU print, CPU print): p1 {s['same_crop_cosine']['p1']:.4f}, "
           f"p5 {s['same_crop_cosine']['p5']:.4f}, p50 {s['same_crop_cosine']['p50']:.4f}, "
           f"min {s['same_crop_cosine']['min']:.4f}, under 0.99: {s['same_crop_cosine']['under_0.99']}",
           f"- |likeness(NPU) - likeness(CPU)| to each kept print ({s['likeness_delta_per_kept_print']['n']}): "
           f"p50 {s['likeness_delta_per_kept_print']['p50']:.4f}, p99 {s['likeness_delta_per_kept_print']['p99']:.4f}, "
           f"max {s['likeness_delta_per_kept_print']['max']:.4f}",
           f"- the same, to each person (their best print, as the decision reads it; "
           f"{s['likeness_delta_per_person']['n']}): p50 {s['likeness_delta_per_person']['p50']:.4f}, "
           f"p99 {s['likeness_delta_per_person']['p99']:.4f}, max {s['likeness_delta_per_person']['max']:.4f}",
           f"- CPU likenesses within 0.02 of a bar: {s['checks_within_0.02_of_a_bar_cpu']}",
           f"- bar flips: {s['flips']}", ""]
    out.append("| eyes apart | checks | same-crop p5 | min | Δ p99 | Δ max |")
    out.append("|---|---|---|---|---|---|")
    for band, b in s["by_eye_band"].items():
        out.append(f"| {band} | {b['checks']} | {b['same_p5']:.4f} | {b['same_min']:.4f} | "
                   f"{b['delta_p99']:.4f} | {b['delta_max']:.4f} |")
    if flips:
        out += ["", "| check | person | bar | CPU | NPU | CPU margin | NPU margin |", "|---|---|---|---|---|---|---|"]
        for f in flips[:most]:
            where = " ".join(f"{k}={f[k]}" for k in ("session", "look", "name", "set", "eye_px") if k in f)
            out.append(f"| {where} | {f['person']} | {f['bar']:g} | {f['cpu']:.4f} | {f['npu']:.4f} | "
                       f"{f['cpu_margin']:+.4f} | {f['npu_margin']:+.4f} |")
        if len(flips) > most:
            out.append(f"| ... {len(flips) - most} more in the JSON | | | | | | |")
    out.append("")
    return out
