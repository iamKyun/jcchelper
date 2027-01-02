"""Check local PC board annotations against the identity trainer's input.

Only anonymous batch numbers and counts leave this process. Source metadata
is supplied by the reviewer, never guessed from a file name or a prediction.
"""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re

import cv2
import numpy as np

from eval_identity import VIEWS, recording_groups

GROUPS = ("source", "session", "game", "cluster")
VERIFIED_VIEWS = ("own", "opponent")


def metadata(row, defaults=None, *, historical=False):
    if row.get("synthetic"):
        raise ValueError("A rendered view is not a recording")
    fields = {k: row.get(k, v) for k, v in (defaults or {}).items() if k in GROUPS}
    fields.update({k: row[k] for k in GROUPS if k in row})
    if (not historical and "source" not in fields) or any(
            not isinstance(s, str) or not s.strip() for s in fields.values()):
        raise ValueError("Missing or empty recording identifiers")
    return {k: s.strip().casefold() for k, s in fields.items()}


def load_png(root, name, board=False):
    if not isinstance(name, str) or (board and not re.fullmatch(r"[a-zA-Z0-9_.-]+[.]png", name)):
        raise ValueError("Invalid local image name")
    path = (root / name).resolve()
    if (Path(name).is_absolute() or not path.is_relative_to(root) or not path.is_file()
            or (board and path.parent != root)):
        raise ValueError("Invalid image location")
    image = cv2.imdecode(np.frombuffer(path.read_bytes(), np.uint8), cv2.IMREAD_COLOR)
    if image is None:
        raise ValueError("Unreadable image")
    h, w = image.shape[:2]
    if board:
        if not (1280 <= w <= 4096 and abs(w * 9 - h * 16) <= h * 16 // 100):
            raise ValueError("Expected a native wide PC frame")
    elif (w, h) != (40, 48):
        raise ValueError("Expected a 40 by 48 identity crop")
    return image


def fingerprint(image):
    return hashlib.sha256(image.tobytes()).digest()


def extract(image, annotation):
    # Use the same pixel centres as pieces::crop. Annotation coordinates
    # are used here for duplicate detection only, never for model scoring.
    h, w = image.shape[:2]
    x, y, zone, _ = annotation
    if (type(x) is not int or type(y) is not int or not (0 <= x < w and 0 <= y < h)
            or zone not in ("f", "b")):
        raise ValueError("Invalid board annotation")
    side, height = w * 56 // 1000, h * (116 if zone == "b" else 121) // 1000
    xx = x - side // 2 + side * (np.arange(40) * 2 + 1) // 80
    yy = y + h * 10 // 1000 + height * (np.arange(48) * 2 + 1) // 96
    if xx.min() < 0:
        raise ValueError("Cropped bar outside the board")
    return image[yy.clip(max=h - 1)[:, None], xx.clip(max=w - 1)[None, :]]


def board_thumbnail(image):
    # Compare the central play area, ignoring changed account masks and shop UI.
    # A match is a reason to review a possible rebroadcast, never proof of origin.
    h, w = image.shape[:2]
    board = image[h // 4:h * 4 // 5, w // 6:w * 5 // 6]
    return cv2.resize(board, (64, 36), interpolation=cv2.INTER_AREA)


def similar_boards(thumbnails, candidates):
    """Flag near-copies after mild compression or resizing, counting each frame once."""
    counts = defaultdict(int)
    for key, batches in candidates.items():
        tiny = thumbnails[key]
        # One intensity level per channel on average. Exact copies are
        # accounted for separately, and comparison never merges recordings.
        if any(key != other and cv2.norm(tiny, picture, cv2.NORM_L1) <= tiny.size
               for other, picture in thumbnails.items()):
            for batch in batches:
                counts[batch] += 1
    return counts


def replay_frames(path, seasons, *, historical=False):
    root = path.resolve().parent
    dataset = json.loads(path.read_text(encoding="utf-8-sig"))
    if (type(dataset["set"]) is not int or dataset["set"] <= 0 or not dataset["frames"]
            or dataset.get("synthetic")):
        raise ValueError("Invalid native replay batch")
    seasons.add(dataset["set"])
    for frame in dataset["frames"]:
        meta = metadata(frame, dataset, historical=historical)
        view = frame.get("view", dataset.get("view", "unknown"))
        if view not in VIEWS or not frame["labels"]:
            raise ValueError("Invalid view or empty frame annotations")
        image = load_png(root, frame["file"], board=True)
        pixels = [fingerprint(extract(image, label)) for label in frame["labels"]]
        yield meta, view, fingerprint(image), pixels, board_thumbnail(image)


def audit(records, replays, *, previous=()):
    origins, participants = [], []
    trained, known_test = set(), set()
    for path in records:
        root = path.resolve().parent
        for row in json.loads(path.read_text(encoding="utf-8-sig")):
            split = row["split"]
            if split not in ("train", "valid", "test") or type(row.get("synthetic", False)) is not bool:
                raise ValueError("Invalid training split")
            if row.get("synthetic"):
                if split != "train":
                    raise ValueError("Synthetic views cannot enter validation or tests")
                trained.add(fingerprint(load_png(root, row["path"])))
                continue
            origins.append(metadata(row))
            participants.append(split)
            if split in ("train", "valid"):
                trained.add(fingerprint(load_png(root, row["path"])))
            else:
                known_test.add(fingerprint(load_png(root, row["path"])))
    if "train" not in participants or not replays:
        raise ValueError("Expected real training records and at least one annotated batch")
    batches, seen, crops, sets = [], defaultdict(set), defaultdict(set), set()
    known_boards, thumbnails = set(), {}
    history = dict(frames=0, missing_groups=0, missing_source=0)
    partial_groups = set()
    # Previously evaluated full boards often have no entry in the training manifest.
    # Treat them as test evidence, not as another candidate for a fresh evaluation.
    for path in previous:
        for meta, _, token, pixels, tiny in replay_frames(path, sets, historical=True):
            history["frames"] += 1
            history["missing_groups"] += int(not all(k in meta for k in GROUPS))
            if "source" in meta:
                origins.append(meta)
                participants.append("test")
            else:
                # Preserve the limited evidence in old annotations. A missing
                # source never becomes an invented recording or a new sample.
                history["missing_source"] += 1
                partial_groups.update(meta.items())
            known_boards.add(token)
            thumbnails[token] = tiny
            known_test.update(pixels)
    for index, path in enumerate(replays, 1):
        batch = dict(batch=index, frames=0, positions=0, matched_pixels=0,
                     known_test_pixels=0, known_test_frames=0, repeated_frames=0,
                     repeated_views=0, missing_groups=0, views=dict.fromkeys(VIEWS, 0))
        batches.append(batch)
        views = set()
        for meta, view, token, pixels, tiny in replay_frames(path, sets):
            batch["frames"] += 1
            batch["views"][view] += 1
            batch["missing_groups"] += int(not all(k in meta for k in GROUPS))
            origins.append(meta)
            participants.append(index)
            batch["known_test_frames"] += int(token in known_boards)
            if index in seen[token]:
                batch["repeated_frames"] += 1
            seen[token].add(index)
            thumbnails[token] = tiny
            # A changed HUD or reordered labels do not make the same set of
            # annotated positions a new view.
            signature = frozenset(pixels)
            batch["repeated_views"] += int(signature in views)
            views.add(signature)
            for key in pixels:
                crops[key].add(index)
                batch["positions"] += 1
                batch["matched_pixels"] += int(key in trained)
                batch["known_test_pixels"] += int(key in known_test)
    if len(sets) != 1:
        raise ValueError("Use one season per comparison")
    groups = recording_groups(origins)
    members = defaultdict(set)
    for row, tag in zip(origins, participants, strict=True):
        tags = members[groups[row["source"]]]
        tags.add(tag)
        if partial_groups.intersection(row.items()):
            tags.add("test")
    near = similar_boards(thumbnails, seen)
    for batch in batches:
        k = batch["batch"]
        related = [tags for tags in members.values() if k in tags]
        batch.update(recordings=len(related), similar_frames=near[k],
                     linked_to_fit=sum(bool(tags & {"train", "valid"}) for tags in related),
                     linked_to_test=sum("test" in tags for tags in related),
                     shared_groups=sum(any(isinstance(t, int) and t != k for t in tags) for tags in related),
                     shared_crops=sum(k in tags and len(tags) > 1 for tags in crops.values()),
                     shared_frames=sum(k in tags and len(tags) > 1 for tags in seen.values()))
        batch["separate"] = not any(batch[key] for key in
                                    ("linked_to_fit", "matched_pixels", "shared_groups", "shared_frames", "shared_crops"))
        # Preserve the historical fit-set check for regression runs. A fresh
        # evaluation additionally requires an unused, fully attributed batch.
        view = next((v for v in VERIFIED_VIEWS if batch["views"][v] == batch["frames"]), None)
        batch["independent"] = batch["separate"] and view is not None and not any(
            batch[key] for key in ("linked_to_test", "known_test_pixels", "known_test_frames",
                                   "missing_groups", "repeated_frames", "repeated_views", "similar_frames"))
        batch["independent_view"] = view if batch["independent"] else None
    return {"set": sets.pop(), "history": history, "batches": batches}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=Path, required=True, action="append")
    parser.add_argument("--previous", type=Path, action="append", default=[],
                        help="Include a previously evaluated labels.json as test history. Repeatable.")
    parser.add_argument("--require-independent", choices=VERIFIED_VIEWS,
                        help="Fail unless every candidate is fresh and has this verified board view.")
    parser.add_argument("replays", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        report = audit(args.records, args.replays, previous=args.previous)
    except (ValueError, KeyError, TypeError, OSError, AttributeError, cv2.error):
        parser.error("Check recording IDs, splits, local paths and annotated native frames.")
    print(json.dumps(report, indent=2))
    if not all(row["separate"] for row in report["batches"]):
        raise SystemExit("Overlapping batches are for regression checks only.")
    if args.require_independent and any(row["independent_view"] != args.require_independent
                                        for row in report["batches"]):
        raise SystemExit("An independent batch with the requested board view is required.")


if __name__ == "__main__":
    main()
