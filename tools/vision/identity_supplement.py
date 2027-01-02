"""Offline identity trials that can add names only after the reviewed model abstains."""
from collections import Counter, defaultdict
import io

import numpy as np
import torch
from torch import nn

from eval_identity import recording_groups, withheld_labels
from identity_stability import measure, predictions


MIN_FRAMES, MIN_TRAIN_GROUPS = 8, 2
MIN_POSITIONS, MIN_ZONE_GROUPS = 4, 2
LEVELS = (.99, .995, .998, .999, .9995, .9999)
CONFLICT_FLOOR = .99


def eligible_ids(rows, existing, *, evidence=None):
    # Repeated renderings of one sprite cannot stand in for another recording.
    train = [r for r in rows if r["split"] == "train" and not r.get("synthetic")]
    groups = recording_groups(train)
    frames = defaultdict(set)
    for row in train:
        key = row["label"]
        if key == "?" or row.get("view") == "opponent":
            continue
        source = row["source"].strip().casefold()
        frame = (source, row.get("time", row["path"]))
        if "cluster" in row:
            frame = ("cluster", row["cluster"].strip().casefold())
        frames[key].add((groups[source], frame))
    counts = {key: (len(samples), len({source for source, _ in samples}))
              for key, samples in frames.items()}
    if evidence is not None:
        evidence.update(counts)
    return {key for key, (n, groups) in counts.items()
            if key not in existing and n >= MIN_FRAMES and groups >= MIN_TRAIN_GROUPS}


def zone_evidence(selected, recordings, zones):
    """The same classifier runs on both zones; neither can certify the other."""
    return {name: len(set(recordings[selected & (zones == zone)]))
            for zone, name in (("f", "field"), ("b", "bench"))}


def calibrate(logits, ids, expected, available, eligible, floor, recordings, zones, stress=None):
    """Only score rejected validation positions. Do not trade a wrong name for more hits."""
    if (logits.shape != (len(expected), len(ids)) or available.shape != expected.shape
            or recordings.shape != expected.shape or zones.shape != expected.shape
            or not np.isin(zones, ["f", "b"]).all()):
        raise ValueError("Mismatched validation rows")
    if stress is not None and (stress.shape != (2, len(ids)) or not np.isfinite(stress).all()
                               or (stress < 0).any() or (stress > 1).any()):
        raise ValueError("Invalid supplemental stability scores")
    top, scores = predictions(logits)
    gates, hits = {}, 0
    for i, key in enumerate(ids):
        if key not in eligible:
            continue
        # A confident conflict with a known hero vetoes the entire new class.
        # Unknown positions can only raise a gate, never certify a name.
        if stress is not None and stress[0, i] >= LEVELS[0]:
            continue
        selected = available & (top == i)
        for level in LEVELS:
            if stress is not None and stress[1, i] >= max(level, floor):
                continue
            accepted = selected & (scores >= max(level, floor))
            n = int(accepted.sum())
            if n < MIN_POSITIONS or min(zone_evidence(accepted, recordings, zones).values()) < MIN_ZONE_GROUPS:
                break
            if (expected[accepted] == key).all():
                gates[key] = max(level, floor)
                hits += n
                break
    return gates, hits


class PrimaryProjection(nn.Module):
    """Pool withdrawn primary logits into unknown, preserving all other probabilities."""
    def __init__(self, classifier, original, retained, roster):
        super().__init__()
        if (not retained or original[0] != "?" or retained[0] != "?"
                or retained != [k for k in original if k in retained]
                or len(retained) >= len(original)):
            raise ValueError("Invalid primary projection")
        self.cnn = classifier
        self.register_buffer("original_ix", torch.tensor([roster.index(k) for k in original[1:]]))
        self.register_buffer("keep", torch.tensor([original.index(k) for k in retained[1:]], dtype=torch.long))
        discarded = [i for i, k in enumerate(original) if i == 0 or k not in retained]
        self.register_buffer("pool", torch.tensor(discarded))

    def project(self, logits):
        unknown = torch.logsumexp(logits.index_select(1, self.pool), 1, keepdim=True)
        return torch.cat([unknown, logits.index_select(1, self.keep)], 1)

    def forward(self, x):
        return self.project(self.cnn(x))


def restore_primary(state, roster, base_ids, build):
    order = state.get("base.original_ix")
    if order is None:
        return build(len(base_ids))
    if (order.dtype != torch.long or order.ndim != 1 or not len(order)
            or order.tolist() != sorted(set(order.tolist())) or order.min() < 0 or order.max() >= len(roster)):
        raise ValueError("Invalid primary labels")
    original = ["?"] + [roster[i] for i in order.tolist()]
    base = PrimaryProjection(build(len(original)), original, base_ids, roster)
    for key, expected in base.named_buffers(recurse=False):
        received = state.get("base." + key)
        if received is None or received.dtype != expected.dtype or not torch.equal(received, expected):
            raise ValueError("Primary projection changed")
    return base


class SupplementalClassifier(nn.Module):
    """One graph, one CPU session. The output contains only approved classes."""
    def __init__(self, base, extra, base_ids, extra_ids, threshold, gates, roster=None, *, check_conflicts=False):
        super().__init__()
        self.base, self.extra = base, extra
        if not gates or not set(gates) <= set(extra_ids) - set(base_ids) - {"?"}:
            raise ValueError("No independent extra classes")
        if not .95 <= threshold < 1 or not all(threshold <= level < 1 for level in gates.values()):
            raise ValueError("Invalid supplemental threshold")
        self.ids = ["?"] + sorted(set(base_ids[1:]) | set(gates))

        def indices(name, data):
            self.register_buffer(name, torch.tensor(data, dtype=torch.long))

        self.register_buffer("threshold", torch.tensor(threshold, dtype=torch.float32))
        # Values above 1 leave unverified and primary classes permanently disabled.
        self.register_buffer("gates", torch.tensor([gates.get(k, 2.) for k in extra_ids], dtype=torch.float32))
        indices("base_ix", [base_ids.index(k) if k in base_ids else 0 for k in self.ids])
        self.register_buffer("base_mask", torch.tensor([k in base_ids for k in self.ids]))
        indices("extra_ix", [extra_ids.index(k) if k in gates else 0 for k in self.ids[1:]])
        self.register_buffer("extra_mask", torch.tensor([k in gates for k in self.ids[1:]]))
        indices("discard", [i for i, k in enumerate(extra_ids) if k not in gates])
        if check_conflicts:
            if not isinstance(extra, Agreement) or not set(base_ids) <= set(extra_ids):
                raise ValueError("Conflict checks require two votes covering every primary class")
            indices("peer_ix", [extra_ids.index(k) for k in base_ids])
        else:
            self.register_buffer("peer_ix", None)
        # Preserve even the rejected output labels for editing/retraining. These
        # indices are not referenced by forward(), so the ONNX graph stays lean.
        if roster is not None:
            indices("roster_ix", [roster.index(key) for key in extra_ids[1:]])

    def forward(self, x):
        original, candidate = self.base(x), self.extra(x)
        confidence, index = torch.softmax(original, dim=1).max(dim=1)
        score, picked = torch.softmax(candidate, dim=1).max(dim=1)
        # Keep the primary decision even in the roundoff band around the Rust threshold.
        use = ((index == 0) | (confidence < self.threshold - 1e-5)) & (score >= self.gates.index_select(0, picked))
        primary = torch.where(self.base_mask, original.index_select(1, self.base_ix), -10000.)
        if self.peer_ix is not None:
            # Agreement returns the weaker score, or uniform logits when
            # the two disagree. A veto can only blank a name, never relabel it.
            conflict = ((index != 0) & (confidence >= self.threshold)
                        & (picked != 0) & (score >= CONFLICT_FLOOR)
                        & (picked != self.peer_ix.index_select(0, index)))
            primary = torch.where(conflict[:, None], torch.zeros_like(primary), primary)
        # Discarded logits still count against the new name's confidence.
        unknown = torch.logsumexp(candidate.index_select(1, self.discard), 1, keepdim=True)
        kept = torch.where(self.extra_mask, candidate.index_select(1, self.extra_ix), -10000.)
        return torch.where(use[:, None], torch.cat([unknown, kept], 1), primary)


class Agreement(nn.Module):
    """Return the weaker vote. A disagreement is a uniform, rejected prediction."""
    def __init__(self, first, second):
        super().__init__()
        self.first = first
        self.second = second

    @staticmethod
    def vote(logits):
        # Softmax rounds sufficiently confident votes to 1.0. Log odds keep
        # the ordering of those votes in both PyTorch and the CPU export.
        top, index = logits.max(1, keepdim=True)
        rest = logits.scatter(1, index, -10000.)
        return top - torch.logsumexp(rest, 1, keepdim=True), index

    def forward(self, x):
        a, b = self.first(x), self.second(x)
        pa, ia = self.vote(a)
        pb, ib = self.vote(b)
        return torch.where(ia == ib, torch.where(pa < pb, a, b), torch.zeros_like(a))


def restore_extra(state, n, build):
    def branch(prefix):
        return build(n, state[prefix + "0.weight"].size(0) == 24)

    if "extra.first.0.weight" in state:
        return Agreement(branch("extra.first."), branch("extra.second."))
    return branch("extra.")


def restore_supplement(state, spec):
    """Recreate a fixed pair of CNNs and independently rebuild their output routing."""
    from classifiers import check_labels
    from train_identity import build
    check_labels(spec["roster"])
    roster = [key for key, _ in spec["roster"]]
    ids = spec["ids"]
    mask, order, scores = (state.get(k) for k in ("base_mask", "roster_ix", "gates"))
    if (not ids or ids != sorted(set(ids)) or not set(ids) <= set(roster)
            or mask is None or mask.dtype != torch.bool or mask.shape != (len(ids) + 1,) or not mask[0]
            or order is None or order.dtype != torch.long or order.ndim != 1 or not len(order)
            or order.tolist() != sorted(set(order.tolist())) or order.min() < 0 or order.max() >= len(roster)
            or scores is None or scores.dtype != torch.float32 or scores.shape != (len(order) + 1,)):
        raise ValueError("Invalid supplemental identity mapping")
    base_ids = ["?"] + [k for k, keep in zip(ids, mask[1:]) if keep]
    extra_ids = ["?"] + [roster[i] for i in order.tolist()]
    gates = {key: value for key, value in zip(extra_ids, scores.tolist()) if value != 2.}
    if len(base_ids) < 3 or any(not .99 <= level < 1 for level in gates.values()):
        raise ValueError("Invalid supplemental identity thresholds")
    base = restore_primary(state, roster, base_ids, build)
    net = SupplementalClassifier(base, restore_extra(state, len(extra_ids), build),
                                 base_ids, extra_ids, spec["threshold"], gates, roster,
                                 check_conflicts="peer_ix" in state)
    if net.ids[1:] != ids or any(name not in state or state[name].dtype != value.dtype
                                 or not torch.equal(state[name], value)
                                 for name, value in net.named_buffers(recurse=False)):
        raise ValueError("Supplemental identity routing changed")
    return net


def load_agreement(paths, library, records_digest, plan):
    """Use only independently trained supplemental weights from the same split."""
    from classifiers import export, restore, sha
    from eval_identity import checked_spec
    from train_identity import read

    if len(paths) != 2 or paths[0].resolve() == paths[1].resolve():
        raise ValueError("Two different supplemental trials are required")
    branches, parents = [], []
    for path in paths:
        spec = checked_spec(path, library)
        report = read(path / "metrics.json")
        weights = (path / "identity.safetensors").read_bytes()
        if (report.get("validation_only") is not True or report.get("records_sha256") != records_digest
                or report.get("supplement", {}).get("primary_sha256") != plan.digest
                or report.get("model_sha256") != spec["sha256"]
                or report.get("editable_sha256") != sha(weights)
                or spec["threshold"] != plan.threshold):
            raise ValueError("Agreement trials must use the same verified base, records and weights")
        model = restore("identity", weights, spec)
        if not isinstance(model, SupplementalClassifier) or not isinstance(model.extra, nn.Sequential):
            raise ValueError("Expected a single supplemental CNN per trial")
        if ([plan.roster[i] for i in model.roster_ix.tolist()] != plan.ids[1:]
                or sha(export("identity", model)) != spec["sha256"]):
            raise ValueError("Agreement labels or runtime weights differ")
        branches.append(model.extra)
        parents.append({k: report[k] for k in ("model_sha256", "editable_sha256", "recipe",
                                               "seed", "epochs", "best_epoch", "balance_zones",
                                               "synthetic_fraction")})
    if all(torch.equal(a, b) for a, b in zip(branches[0].parameters(), branches[1].parameters())):
        raise ValueError("Duplicate agreement weights")
    return Agreement(*branches).eval(), parents


class SupplementPlan:
    abstain = None

    def __init__(self, path, library, rows, ids, validation):
        from classifiers import checked, export
        from eval_identity import checked_spec
        from train_identity import build, read, session
        for ext in (".json", ".onnx"):
            name = "identity" + ext
            checked(name, (path / name).read_bytes())
        spec = checked_spec(path, library)
        primary = read(path / "metrics.json")
        sources = {r["source"].strip().casefold(): r["split"] for r in rows if not r.get("synthetic")}
        if not primary.get("sources") or any(sources.get(k.strip().casefold()) != group
                                             for k, group in primary["sources"].items()):
            raise ValueError("Primary and supplemental recordings must retain their original split")
        raw = checked("identity.pt", (path / "identity.pt").read_bytes())
        self.base = build(len(spec["ids"]) + 1).eval()
        self.base.load_state_dict(torch.load(io.BytesIO(raw), map_location="cpu", weights_only=True))
        if export("identity", self.base) != (path / "identity.onnx").read_bytes():
            raise ValueError("Primary checkpoint and runtime model differ")
        self.ids, self.original = ids, ["?"] + spec["ids"]
        self.roster = [key for key, _ in spec["roster"]]
        self.digest, self.threshold = spec["sha256"], spec["threshold"]
        self.withdrawn = withheld_labels(spec)
        if self.withdrawn:
            keep = [key for key in self.original if key not in self.withdrawn]
            self.base = PrimaryProjection(self.base, self.original, keep, self.roster).eval()
            self.original = keep
        self.training = {}
        self.eligible = eligible_ids(rows, set(self.original), evidence=self.training)
        checked_rows = [r for r in rows if r["split"] == "valid"]
        groups = recording_groups(checked_rows)
        self.expected = np.array([r["label"] for r in checked_rows])
        self.zones = np.array([r["zone"] for r in checked_rows])
        self.recordings = np.array([groups[r["source"].strip().casefold()] for r in checked_rows])
        if len(self.expected) != len(validation) or not self.eligible:
            raise ValueError("Missing validation positions or real training evidence")
        run = session(path / "identity.onnx")
        logits = np.concatenate([run.run(None, {"rgb": validation[i:i+32]})[0]
                                 for i in range(0, len(validation), 32)])
        if self.withdrawn:
            logits = self.base.project(torch.from_numpy(logits)).numpy()
        index, score = predictions(logits)
        self.available = (index == 0) | (score < self.threshold - 1e-5)
        self.old = np.where(score >= self.threshold, np.array(self.original)[index], "?")

    def fit(self, scores, stress=None):
        return calibrate(scores, self.ids, self.expected, self.available, self.eligible,
                         self.threshold, self.recordings, self.zones, stress)

    def rank(self, scores):
        gates, hits = self.fit(scores)
        return (hits, len(gates)) if hits else None

    def screening_report(self, top, confidence, before, stress):
        """Explain the frozen gates. Never use these summaries for model selection."""
        by_id = {}
        floor = max(LEVELS[0], self.threshold)
        indices = {key: i for i, key in enumerate(self.ids)}
        for key in self.roster:
            frames, groups = self.training.get(key, (0, 0))
            target = self.expected == key
            available = self.available & target
            total_groups = zone_evidence(target, self.recordings, self.zones)
            zones = zone_evidence(available, self.recordings, self.zones)
            item = {"train_frames": frames, "train_groups": groups,
                    "validation_positions": int(target.sum()), "available_positions": int(available.sum()),
                    "validation_groups": total_groups, "available_groups": zones}
            if key in self.original:
                reason = "primary"
            elif not frames:
                reason = "no_real_training"
            elif groups < MIN_TRAIN_GROUPS:
                reason = "training_groups"
            elif frames < MIN_FRAMES:
                reason = "training_frames"
            elif key not in indices:
                reason = "missing_output"
            else:
                i = indices[key]
                picked = self.available & (top == i)
                selected = picked & (confidence >= floor)
                matched = selected & target
                top_groups = zone_evidence(picked & target, self.recordings, self.zones)
                matched_groups = zone_evidence(matched, self.recordings, self.zones)
                item.update(correct_top=int((picked & target).sum()), groups_top=top_groups,
                            correct_at_floor=int(matched.sum()),
                            groups_at_floor=matched_groups, conflicts_at_floor=int((selected & ~target).sum()))
                if key in before:
                    item["gate_before_stress"] = before[key]
                    if stress is not None:
                        item.update(stress_named=float(stress[0, i]), stress_unknown=float(stress[1, i]))
                    if key in self.gates:
                        reason = "accepted"
                        item["gate"] = self.gates[key]
                    elif stress[0, i] >= LEVELS[0]:
                        reason = "stress_named"
                    else:
                        reason = "stress_unknown"
                elif item["validation_positions"] < MIN_POSITIONS:
                    reason = "validation_positions"
                elif min(total_groups.values()) < MIN_ZONE_GROUPS:
                    reason = "validation_groups"
                elif min(zones.values()) < MIN_ZONE_GROUPS:
                    reason = "primary_reserved"
                elif item["correct_top"] < MIN_POSITIONS:
                    reason = "prediction_positions"
                elif min(top_groups.values()) < MIN_ZONE_GROUPS:
                    reason = "prediction_groups"
                elif item["correct_at_floor"] < MIN_POSITIONS:
                    reason = "below_threshold"
                elif min(matched_groups.values()) < MIN_ZONE_GROUPS:
                    reason = "threshold_groups"
                else:
                    # Enough correct positions at the floor, but no tried gate
                    # could eliminate all conflicts while retaining both zones.
                    reason = "validation_conflicts"
            by_id[key] = dict(item, reason=reason)
        return {"floor": floor, "counts": dict(Counter(r["reason"] for r in by_id.values())), "by_id": by_id}

    def check_primary(self, top, confidence):
        # Reconstruct the exact allowed omissions before exporting to ONNX.
        # Do not accept a lost correct name, an unverified position or an
        # unexplained switch, even if the total error count goes down.
        peers = np.array(self.ids)[top]
        veto = ((self.old != "?") & (peers != "?") & (self.old != peers)
                & (confidence >= CONFLICT_FLOOR))
        if np.any(veto & (peers != self.expected)):
            raise ValueError("Conflict check would suppress a correct or unverified primary name")
        return veto

    def freeze(self, net, scores, validation=None, *, check_conflicts=False):
        if check_conflicts and (validation is None or not isinstance(net, Agreement)):
            raise ValueError("Conflict checks require a stable agreement trial")
        self.gates, self.hits = self.fit(scores)
        before, stress = self.gates, None
        if validation is not None:
            stress = measure(validation, self.ids, self.expected, lambda x: net(torch.from_numpy(x)).numpy())
            self.gates, self.hits = self.fit(scores, stress)
            if not before.keys() >= self.gates.keys():
                raise ValueError("No safe supplemental calibration after stability checks")
            self.stability = {
                "excluded": sorted(before.keys() - self.gates.keys()),
                "tightened": sorted(k for k in self.gates if self.gates[k] > before[k]),
                "named_conflicts": sorted(k for i, k in enumerate(self.ids)
                                          if k in before and stress[0, i] >= LEVELS[0]),
            }
        top, confidence = predictions(scores)
        self.screening = self.screening_report(top, confidence, before, stress)
        if stress is not None and not self.gates:
            rejected = {key: self.screening["by_id"][key]["reason"] for key in before}
            raise ValueError(f"No safe supplemental calibration after stability checks: {rejected}")
        levels = np.array([self.gates.get(k, 2.) for k in self.ids], dtype=np.float32)
        self.accepted = self.available & (confidence >= levels[top])
        self.abstain = self.check_primary(top, confidence) if check_conflicts else None
        return SupplementalClassifier(self.base, net, self.original, self.ids,
                                      self.threshold, self.gates, self.roster,
                                      check_conflicts=check_conflicts).eval()

    def audit(self, logits, ids):
        index, score = predictions(logits)
        now = np.where(score >= self.threshold, np.array(ids)[index], "?")
        primary = self.old if self.abstain is None else np.where(self.abstain, "?", self.old)
        if len(now) != len(self.old) or np.any((self.old != "?") & (primary != now)):
            raise ValueError("Export changed a primary decision")
        added = (self.old == "?") & (now != "?")
        if (not np.array_equal(added, self.accepted) or int(added.sum()) != self.hits
                or (now[added] != self.expected[added]).any()
                or set(now[added]) != set(self.gates)):
            raise ValueError("Export changed supplemental validation results")
        counts = {key: len(set(self.recordings[added & (now == key)])) for key in self.gates}
        by_zone = {key: zone_evidence(added & (now == key), self.recordings, self.zones) for key in self.gates}
        if any(min(group.values()) < MIN_ZONE_GROUPS for group in by_zone.values()):
            raise ValueError("Insufficient independent field or bench validation recordings")
        return {"primary_sha256": self.digest, "class_thresholds": self.gates,
                "withdrawn_primary_labels": sorted(self.withdrawn), "screening": self.screening,
                "validation_recordings_by_id": counts,
                "validation_recordings_by_zone": by_zone,
                "validation_added": self.hits, "primary_names": int((self.old != "?").sum()),
                "conflicts_checked": self.abstain is not None,
                "primary_abstained": int(self.abstain.sum()) if self.abstain is not None else 0}
