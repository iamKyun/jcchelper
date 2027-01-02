"""Train a small, CPU-deployable identity CNN from reviewed local PC board crops."""
import argparse
import copy
from collections import Counter
import hashlib
import json
from pathlib import Path
import time

import cv2
import numpy as np
import onnxruntime as ort
import torch
from torch import nn
from torch.nn import functional as F


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")


def check_groups(row, groups):
    # Older crop sets have only a recording ID. Never infer ownership from a crop.
    if row.get("view", "unknown") not in ("own", "opponent", "unknown"):
        raise ValueError("Invalid board owner")
    if type(row.get("synthetic", False)) is not bool:
        raise ValueError("Invalid synthetic marker")
    if row.get("synthetic") and (row["split"] != "train" or row.get("view", "unknown") != "unknown"
                                 or row.get("label") == "?" or "game" in row or "session" in row):
        raise ValueError("Synthetic identities are only for training, never an observed match")
    for field in ("source", "session", "game", "cluster"):
        if field != "source" and field not in row:
            continue
        value = row.get(field)
        if not isinstance(value, str) or not value.strip():
            raise ValueError("Missing recording, match or near-duplicate group")
        if groups.setdefault((field, value.strip().casefold()), row["split"]) != row["split"]:
            raise ValueError(f"{field} split across sets")


def split_summary(rows):
    """Keep local recording and game identifiers out of metrics and stdout."""
    from eval_identity import recording_groups
    result = {}
    for split in ("train", "valid", "test"):
        part = [r for r in rows if r["split"] == split and not r.get("synthetic")]
        simulated = [r for r in rows if r["split"] == split and r.get("synthetic")]
        result[split] = {
            "synthetic": len(simulated),
            "synthetic_classes": len({r["label"] for r in simulated}),
            "recordings": len(set(recording_groups(part).values())),
            "games": len({r["game"].strip().casefold() for r in part})
            if part and all(r.get("game") for r in part) else None,
            "clusters": len({r["cluster"].strip().casefold() for r in part})
            if part and all(r.get("cluster") for r in part) else None,
            "by_view": dict(Counter(r.get("view", "unknown") for r in part)),
        }
    return result


def dataset(file, ids, season_ids=None):
    # Output classes are fixed from training only. A season champion absent
    # from training remains a known positive in validation and test. Give
    # it an unreachable index so no prediction can falsely match it.
    classes = {key: i for i, key in enumerate(ids)}
    roster = set(ids) if season_ids is None else set(season_ids) | {"?"}
    if not ids or ids[0] != "?" or len(classes) != len(ids) or not set(ids) <= roster:
        raise ValueError("Invalid training classes or season roster")
    rows = read(file)
    images, targets, groups, seen = [], [], {}, {}
    root = file.resolve().parent
    for row in rows:
        split, key = row["split"], row["label"]
        if split not in ("train", "valid", "test") or row["zone"] not in ("f", "b"):
            raise ValueError("Bad split or board zone")
        check_groups(row, groups)
        path = (root / row["path"]).resolve()
        if not path.is_relative_to(root) or not path.is_file() or key not in roster:
            raise ValueError("Bad crop path or unknown season ID")
        if split == "train" and key not in classes:
            raise ValueError("Training label missing from model classes")
        crop = cv2.imread(str(path), cv2.IMREAD_COLOR)
        if crop is None or crop.shape != (48, 40, 3):
            raise ValueError(f"Expected a 40 by 48 RGB crop at row {len(images) + 1}")
        digest = hashlib.sha256(crop.tobytes()).hexdigest()
        if seen.setdefault(digest, (split, key)) != (split, key):
            raise ValueError("Identical crop in separate sets or with conflicting labels")
        images.append(crop[:, :, ::-1])
        targets.append(classes.get(key, len(ids)))
    x = np.ascontiguousarray(np.stack(images).transpose(0, 3, 1, 2), np.float32) / 127.5 - 1
    return rows, x, np.array(targets, dtype=np.int64)


def downsample_filter(x):
    """Match the two 1:8:1 passes used after the Rust nearest-neighbor crop."""
    x = x.copy()
    x[:, :, :, 1:-1] = (x[:, :, :, :-2] + 8*x[:, :, :, 1:-1] + x[:, :, :, 2:]) / 10
    x[:, :, 1:-1, :] = (x[:, :, :-2, :] + 8*x[:, :, 1:-1, :] + x[:, :, 2:, :]) / 10
    return x


def build(n, wide=False):
    channels = [3, 24, 48, 72, 104] if wide else [3, 20, 36, 56, 80]
    layers = []
    for a, b in zip(channels, channels[1:]):
        layers.extend([nn.Conv2d(a, b, 3, padding=1, bias=False), nn.BatchNorm2d(b),
                       nn.ReLU(), nn.MaxPool2d(2)])
    return nn.Sequential(*layers, nn.Flatten(), nn.Linear(channels[-1] * 6, 144), nn.BatchNorm1d(144),
                         nn.ReLU(), nn.Dropout(.27 if wide else .19), nn.Linear(144, n))


@torch.no_grad()
def update_average(average, network, epoch):
    # Include the moving statistics of batch normalization. Integer counters
    # are copied, not averaged. Evaluation never changes the training network.
    decay = min(.976, 1.0 - 1.0 / (epoch * 64 + 3))
    for target, source in zip(average.state_dict().values(), network.state_dict().values(), strict=True):
        if target.is_floating_point():
            target.lerp_(source, 1 - decay)
        else:
            target.copy_(source)


def augment(x):
    n = len(x)
    def rand(*dims):
        return torch.rand((n, *dims), device=x.device) * 2 - 1
    theta = torch.zeros(n, 2, 3, device=x.device)
    theta[:, 0, 0] = 1 + .09 * rand()
    theta[:, 1, 1] = 1 + .09 * rand()
    theta[:, 0, 2] = .095 * rand()
    theta[:, 1, 2] = .11 * rand()
    grid = F.affine_grid(theta, x.size(), align_corners=False)
    x = F.grid_sample(x, grid, padding_mode="border", align_corners=False)
    x = x * (1 + .17 * rand(1, 1, 1)) + .09 * rand(3, 1, 1) + .10 * rand(1, 1, 1)
    # Vary the arena and the item strip more than the central character.
    border = (grid[:, :, :, 0].abs() > .69) | (grid[:, :, :, 1].abs() > .74)
    x = x + border[:, None] * .29 * rand(3, 1, 1)
    return (x + .035 * torch.randn_like(x)).clamp(-1, 1)


def metrics(logits, y, selected, threshold):
    if not np.isfinite(logits).all():
        raise ValueError("Non-finite classifier output")
    probabilities = torch.softmax(torch.tensor(logits), 1).numpy()
    preds = probabilities.argmax(1)
    scores = probabilities.max(1)
    accept = (preds != 0) & (scores >= threshold) & selected
    right = accept & (preds == y)
    known, negative = selected & (y > 0), selected & (y == 0)
    return {"total": int(selected.sum()), "known": int(known.sum()),
            "correct": int(right.sum()), "wrong": int(accept.sum() - right.sum()),
            "uncovered": int((selected & (y >= logits.shape[1])).sum()),
            "miss": int((known & ~accept).sum()), "wrong_id": int((known & accept & ~right).sum()),
            "negative": int(negative.sum()), "false_name": int((negative & accept).sum()),
            "status": "measured" if known.any() and negative.any() else "unverified",
            "blank": int(selected.sum() - accept.sum())}


def valid_checkpoint(logits, labels):
    """Rank only checkpoints that can pass the exported model's rejection gate."""
    if not np.any(labels == 0) or not np.any(labels > 0):
        raise ValueError("Independent validation needs positives and negatives")
    if not np.isfinite(logits).all():
        raise ValueError("Non-finite classifier output")
    probabilities = torch.softmax(torch.tensor(logits), 1).numpy()
    predicted = probabilities.argmax(1)
    scores = probabilities.max(1)
    for threshold in (.95, .97, .98, .99, .995, .998, .999, .9995, .9999):
        keep = (predicted != 0) & (scores >= threshold)
        if keep.any() and (predicted[keep] == labels[keep]).all():
            # Higher coverage first. Prefer a lower threshold on ties.
            return int(keep.sum()), -threshold
    return None


def validation_threshold(logits, labels):
    best = valid_checkpoint(logits, labels)
    if best is None:
        raise ValueError("No validation threshold retained correct names without errors")
    return -best[1]


def validation_breakdown(rows, ids, logits, threshold):
    """Keep validation coverage and misses separate from unlabelled tiles."""
    samples = [r for r in rows if r["split"] == "valid"]
    if logits.shape != (len(samples), len(ids)) or not np.isfinite(logits).all():
        raise ValueError("Incomplete validation predictions")
    prediction = torch.softmax(torch.tensor(logits), 1).numpy()
    result = {}
    for row, p in zip(samples, prediction):
        label = row["label"]
        top = int(p.argmax())
        guess = ids[top] if p[top] >= threshold else "?"
        sides = result.setdefault(label, {})
        cell = sides.setdefault(row["zone"], {"samples": 0, "correct": 0, "miss": 0, "wrong": 0})
        cell["samples"] += 1
        cell["correct" if guess == label else "miss" if guess == "?" else "wrong"] += 1
    return result


def session(path):
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    options.add_session_config_entry("session.intra_op.allow_spinning", "0")
    options.add_session_config_entry("session.inter_op.allow_spinning", "0")
    return ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])


def sample_weights(labels, zones, balanced, wide=False):
    # Balance zones *within* a class without making rare IDs count more overall.
    weights = np.bincount(labels)[labels].astype(float) ** (-.67 if wide else -.55)
    weights[labels == 0] *= 3.2 if wide else 2.5
    if balanced:
        for label in np.unique(labels):
            mask = labels == label
            _, group, counts = np.unique(zones[mask], return_inverse=True, return_counts=True)
            factors = 1 / np.sqrt(counts[group])
            weights[mask] *= factors / factors.mean()
    return weights / weights.sum()


def training_weights(labels, zones, balanced, wide, synthetic, fraction):
    """Keep simulated views from overwhelming the real scenes and rejection class."""
    if not np.any(synthetic):
        return sample_weights(labels, zones, balanced, wide)
    if np.all(synthetic) or not np.any(labels[~synthetic] > 0) or not np.any(labels[~synthetic] == 0):
        raise ValueError("A mixed trial needs recorded positives and rejection examples")
    if not 0 < fraction <= .5:
        raise ValueError("Bad simulation sampling fraction")
    weights = np.zeros(len(labels), dtype=np.float64)
    for selected, rate in ((~synthetic, 1.0 - fraction), (synthetic, fraction)):
        weights[selected] = rate * sample_weights(labels[selected], zones[selected], balanced, wide)
    return weights


def fit(args, classes, samples, labels, weights, validation, expected, supplement):
    rng = np.random.default_rng(args.seed)
    out = args.out
    dev = args.device
    if dev == "auto":
        dev = "cuda" if torch.cuda.is_available() else "cpu"
    if dev == "cuda":
        torch.cuda.set_per_process_memory_fraction(.18)
    wide = args.recipe == "wide-ema"
    net = build(classes, wide=wide).to(dev)
    candidate = copy.deepcopy(net).eval().requires_grad_(False) if wide else net
    xt = torch.tensor(samples, device=dev)
    yt = torch.tensor(labels, device=dev)
    xv = torch.tensor(validation, device=dev)
    opt = torch.optim.AdamW(net.parameters(), lr=.0025, weight_decay=.015)
    scheduler = torch.optim.lr_scheduler.CosineAnnealingLR(opt, args.epochs)
    print("train", len(samples), "validation", len(xv), "classes", classes-1, "device", dev)
    best, best_epoch = None, 0
    for ep in range(args.epochs):
        net.train()
        for _ in range(max(24, len(samples)//64)):
            ix = torch.tensor(rng.choice(len(samples), 64, p=weights), device=dev)
            loss = F.cross_entropy(net(augment(xt[ix])), yt[ix])
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
            if wide:
                update_average(candidate, net, ep)
            if args.pause:
                if dev == "cuda":
                    torch.cuda.synchronize()
                time.sleep(args.pause)
        scheduler.step()
        net.eval()
        with torch.inference_mode():
            logits = torch.cat([candidate(u) for u in xv.split(64)]).cpu().numpy()
        merit = supplement.rank(logits) if supplement else valid_checkpoint(logits, expected)
        if merit is not None and (best is None or merit > best):
            best, best_epoch = merit, ep + 1
            torch.save(candidate.state_dict(), out/"identity.pt")
        if ep % 5 == 0:
            m = metrics(logits, expected, np.ones(len(expected), bool), .95)
            print(ep+1, m, "calibrated", merit[0] if merit else "rejected", flush=True)
    if best is None:
        raise ValueError("No checkpoint retained correct names without validation errors")
    net = net.cpu().eval()
    net.load_state_dict(torch.load(out/"identity.pt", map_location="cpu", weights_only=True))
    return net, best_epoch


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--records", type=Path, required=True)
    ap.add_argument("--library", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--base", type=Path, help="Reviewed identity model for validation-only supplemental training")
    ap.add_argument("--epochs", type=int, default=54)
    ap.add_argument("--pause", type=float, default=.012)
    ap.add_argument("--seed", type=int, default=1923)
    ap.add_argument("--recipe", choices=("classic", "wide-ema"), default="classic")
    ap.add_argument("--synthetic-fraction", type=float, default=.30)
    ap.add_argument("--balance-zones", action="store_true")
    ap.add_argument("--validation-only", action="store_true", help="Export a candidate without predicting on test crops")
    ap.add_argument("--device", choices=["cpu", "cuda", "auto"], default="cpu")
    ap.add_argument("--stability", action="store_true", help="Audit small variations of supplemental validation crops")
    ap.add_argument("--agreement", nargs=2, type=Path, metavar=("LEFT", "RIGHT"),
                    help="Combine two named supplemental trials after checking the same records")
    ap.add_argument("--check-conflicts", action="store_true",
                    help="Abstain on a primary name contradicted by both supplemental votes")
    args = ap.parse_args()
    if args.check_conflicts and not args.agreement:
        ap.error("Conflict checks require an agreement trial")
    if args.agreement and not (args.base and args.stability and args.validation_only):
        ap.error("Agreement needs a validation-only supplemental trial with stability checks")
    if args.stability and not args.base:
        ap.error("Stability checks require a supplemental identity trial")
    if args.base and (not args.validation_only or args.out.exists()):
        ap.error("A supplemental run needs a new, validation-only output directory")
    if args.recipe != "classic" and not args.validation_only:
        ap.error("Experimental recipes are restricted to validation-only trials")
    if args.epochs < 1 or args.pause < 0:
        ap.error("epochs must be positive and pause must be nonnegative")
    torch.set_num_threads(2)
    cv2.setNumThreads(1)
    torch.manual_seed(args.seed)
    lib, out = read(args.library), args.out
    out.mkdir(exist_ok=True, parents=True)
    roster = sorted([[str(h["id"]), h["name"]] for h in lib["heroes"]])
    keys = {id for id, _ in roster}
    if len(keys) != len(roster) or len(keys) <= 30 or not all(k.isdigit() and n for k,n in roster):
        raise ValueError("Invalid season roster")
    counts = Counter(r["label"] for r in read(args.records) if r["split"] == "train")
    ids = ["?"] + sorted(set(counts) - {"?"})
    if counts["?"] < 20 or len(ids) < 3 or not set(ids[1:]) <= keys:
        raise ValueError("Missing rejection examples, classes or matching heroes")
    rows, x, y = dataset(args.records, ids, keys)
    if any(r.get("view") == "opponent" for r in rows):
        raise ValueError("Opponent crops require a separate evaluation, not the player model")
    splits = np.array([r["split"] for r in rows])
    zone = np.array([r["zone"] for r in rows])
    tr, valid = np.flatnonzero(splits == "train"), splits == "valid"
    synthetic = np.array([bool(rows[i].get("synthetic")) for i in tr])
    if synthetic.any() and not args.validation_only:
        ap.error("Synthetic training data is restricted to validation-only trials")
    if not np.any(valid & (y == 0)) or not np.any(valid & (y > 0)):
        raise ValueError("Independent validation needs positives and negatives")
    if not np.any(splits == "test"):
        raise ValueError("Missing held-out recording")
    validation = downsample_filter(x[valid])
    supplement = None
    if args.base:
        from identity_supplement import SupplementPlan
        supplement = SupplementPlan(args.base, lib, rows, ids, validation)
    records_digest = hashlib.sha256(args.records.read_bytes()).hexdigest()
    if args.agreement:
        from identity_supplement import load_agreement
        net, parents = load_agreement(args.agreement, lib, records_digest, supplement)
    else:
        weights = training_weights(y[tr], zone[tr], args.balance_zones, args.recipe == "wide-ema",
                                   synthetic, args.synthetic_fraction)
        net, best_epoch = fit(args, len(ids), x[tr], y[tr], weights, validation, y[valid], supplement)
    xv = torch.from_numpy(validation)
    if supplement:
        # Recompute gates on CPU, then audit the actual combined ONNX output.
        with torch.inference_mode():
            scores = torch.cat([net(batch) for batch in xv.split(64)]).numpy()
        net = supplement.freeze(net, scores, validation if args.stability else None,
                                check_conflicts=args.check_conflicts)
        ids = net.ids
        mapping = {key: i for i, key in enumerate(ids)}
        y = np.array([mapping.get(row["label"], len(ids)) for row in rows], dtype=np.int64)
        torch.save(net.state_dict(), out/"identity.pt")
    path = out/"identity.onnx"
    torch.onnx.export(net, torch.zeros(1, 3, 48, 40), path, input_names=["rgb"],
                      output_names=["scores"], dynamic_axes={"rgb": {0: "n"}, "scores": {0: "n"}},
                      opset_version=17, dynamo=False)
    from classifiers import check_identity_size
    check_identity_size(path)
    run = session(path)

    def predict(batch):
        return np.concatenate([run.run(None, {"rgb": batch[i:i+32]})[0]
                               for i in range(0, len(batch), 32)])

    # Select both checkpoint and confidence on validation before running the test set.
    logits = predict(validation)
    with torch.inference_mode():
        np.testing.assert_allclose(logits[:16], net(xv[:16]).numpy(), atol=1e-4, rtol=1e-4)
    threshold = supplement.threshold if supplement else validation_threshold(logits, y[valid])
    report = {"by_id": dict(counts), "records_sha256": records_digest,
              "threshold": threshold, "splits": split_summary(rows),
              "model_sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
    if supplement:
        report["supplement"] = supplement.audit(logits, ids)
        if args.stability:
            from identity_stability import check_export
            probes = check_export(validation, ids, supplement.expected, predict, supplement.gates, threshold)
            report["supplement"]["stability"] = dict(supplement.stability, probes=probes)
    if args.agreement:
        report.update(recipe="agreement", parents=parents)
    else:
        report.update(recipe=args.recipe, epochs=args.epochs, seed=args.seed, best_epoch=best_epoch,
                      balance_zones=args.balance_zones,
                      synthetic_fraction=args.synthetic_fraction if synthetic.any() else 0)
    report["recorded_by_id"] = dict(Counter(rows[i]["label"] for i in tr if not rows[i].get("synthetic")))
    report["synthetic_by_id"] = dict(Counter(rows[i]["label"] for i in tr if rows[i].get("synthetic")))
    report["validation_only"] = args.validation_only
    report["validation_by_id"] = validation_breakdown(rows, ids, logits, threshold)
    for split in (("valid",) if args.validation_only else ("valid", "test")):
        subset = splits == split
        if split == "test":
            logits = predict(downsample_filter(x[subset]))
        for side in ("f", "b"):
            report[split + "_" + side] = metrics(logits, y[subset], zone[subset] == side, threshold)
    timing_batch = downsample_filter(x[tr[:10]])
    times = []
    for _ in range(120):
        t = time.perf_counter()
        run.run(None, {"rgb": timing_batch})
        times.append(1000*(time.perf_counter()-t))
    report["cpu_ms_10_median_p95"] = np.percentile(times[10:], [50, 95]).tolist()
    spec = {"format": 1, "set": lib["set"], "roster": roster, "ids": ids[1:],
            "threshold": threshold, "sha256": report["model_sha256"]}
    if supplement:
        from classifiers import editable_model, sha
        editable, _ = editable_model("identity", net.state_dict(), spec, path.read_bytes())
        (out/"identity.safetensors").write_bytes(editable)
        report["editable_sha256"] = sha(editable)
    write(out/"metrics.json", report)
    write(out/"identity.json", spec)
    print(report, flush=True)


if __name__ == "__main__":
    main()
