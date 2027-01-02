"""Offline source checks with synthetic in-memory HUD patterns only."""
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import cv2
import numpy as np

from replay_sources import audit, extract, main


class ReplaySources(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.image = np.random.default_rng(42).integers(0, 256, (720, 1280, 3), dtype=np.uint8)
        self.label = [490, 460, "b", "7"]
        self.row = dict(source="private-recording", path="train.png", split="train",
                        session="stream-day", game="match", cluster="duplicate")
        self.save("train.png", np.zeros((48, 40, 3), np.uint8))

    def save(self, name, data, level=3):
        success, encoded = cv2.imencode(".png", data, [cv2.IMWRITE_PNG_COMPRESSION, level])
        self.assertTrue(success)
        (self.root / name).write_bytes(encoded.tobytes())

    def records(self, *rows):
        path = self.root / "records.json"
        path.write_text(json.dumps(rows or [self.row]), encoding="utf-8")
        return [path]

    def replay(self, name="gameA", image=None, source="unseen", **fields):
        frame = {"file": f"{name}.png", "labels": [self.label], **fields}
        self.save(frame["file"], self.image if image is None else image)
        path = self.root / (name + ".json")
        path.write_text(json.dumps({"set": 19, "source": source, "frames": [frame]}), encoding="utf-8")
        return path

    def grouped(self, name="current", image=None, **fields):
        defaults = dict(source=name, session=name, game=name, cluster=name, view="own")
        return self.replay(name, image, **{**defaults, **fields})

    def cli(self, replay, *options, fails=False):
        output = io.StringIO()
        argv = ["replay_sources", "--records", str(self.records()[0]), *options, str(replay)]
        with patch.object(sys, "argv", argv), redirect_stdout(output):
            if fails:
                with self.assertRaisesRegex(SystemExit, "independent batch"):
                    main()
            else:
                main()
        return json.loads(output.getvalue())["batches"][0]

    def test_isolated_replay_discloses_only_counts(self):
        result = audit(self.records(), [self.replay()])
        self.assertTrue(result["batches"][0]["separate"])
        self.assertEqual(result["batches"][0]["missing_groups"], 1)
        self.assertFalse(result["batches"][0]["independent"])
        self.assertEqual(result["batches"][0]["views"], {"own": 0, "opponent": 0, "unknown": 1})
        for text in ["private", "unseen", "match", "train.png", "gameA", "duplicate"]:
            self.assertNotIn(f'"{text}"', json.dumps(result))

    def test_training_and_validation_links_survive_normalization_and_transitive_joins(self):
        for field in ("source", "game", "session", "cluster"):
            with self.subTest(field=field):
                replay = self.replay(**{field: " " + self.row[field].upper()})
                row = audit(self.records(), [replay])["batches"][0]
                self.assertEqual(row["linked_to_fit"], 1)
                self.assertFalse(row["separate"])
        validation = dict(self.row, split="valid", source="other", session="other",
                          game="other", cluster="linked")
        check = audit(self.records(self.row, validation),
                      [self.replay(session="bridge"), self.replay("gameB", source="third",
                                                                session="bridge", cluster="linked")])
        self.assertEqual([b["linked_to_fit"] for b in check["batches"]], [1, 1])

    def test_identical_crop_cannot_be_renamed_into_holdout(self):
        for zone in ("f", "b"):
            self.label[2] = zone
            crop = extract(self.image, self.label)
            self.assertEqual(crop.shape, (48, 40, 3))
            self.save("train.png", crop, level=9)
            result = audit(self.records(), [self.replay()])
            row = result["batches"][0]
            self.assertFalse(row["separate"])
            self.assertEqual((row["matched_pixels"], row["linked_to_fit"]), (1, 0))

    def test_cross_batch_copies_and_reused_test_recordings_are_distinct(self):
        image = self.image.copy()
        image[1, 1] = 0
        result = audit(self.records(), [self.replay(), self.replay("gameB", image, "another")])
        for batch in result["batches"]:
            self.assertEqual((batch["shared_crops"], batch["shared_frames"]), (1, 0))
            self.assertFalse(batch["separate"])
        held = dict(self.row, source="fresh", split="test", session="B", game="b2", cluster="c3")
        batch = audit(self.records(self.row, held), [self.replay(source="fresh")])["batches"][0]
        self.assertTrue(batch["separate"])
        self.assertEqual(batch["linked_to_test"], 1)
        self.assertFalse(batch["independent"])

    def test_fresh_evaluation_requires_complete_groups_and_the_requested_view(self):
        for view in ("own", "opponent"):
            candidate = self.grouped(view=view)
            row = self.cli(candidate, "--require-independent", view)
            self.assertTrue(row["independent"])
            self.assertEqual(row["independent_view"], view)
            other = "opponent" if view == "own" else "own"
            self.cli(candidate, "--require-independent", other, fails=True)
        for fields in [dict(view="own"), dict(session="s", game="g", cluster="c"),
                       dict(view="unknown", session="s", game="g", cluster="c")]:
            row = self.cli(self.replay(**fields), "--require-independent", "own", fails=True)
            self.assertTrue(row["separate"])
            self.assertFalse(row["independent"])
            self.assertIsNone(row["independent_view"])
        with self.assertRaises(ValueError):
            audit(self.records(), [self.grouped(view="player")])

    def test_known_test_pixels_or_group_do_not_count_as_fresh(self):
        self.save("test.png", extract(self.image, self.label))
        held = dict(source="held", split="test", game="g1", session="s1", cluster="c1", path="test.png")
        records = self.records(self.row, held)
        row = audit(records, [self.grouped()])["batches"][0]
        self.assertTrue(row["separate"])
        self.assertEqual((row["known_test_pixels"], row["linked_to_test"]), (1, 0))
        self.assertFalse(row["independent"])
        for key in ("source", "session", "game", "cluster"):
            with self.subTest(group=key):
                row = audit(records, [self.grouped(image=255-self.image,
                                                   **{key: held[key].upper()})])["batches"][0]
                self.assertTrue(row["separate"])
                self.assertEqual((row["known_test_pixels"], row["linked_to_test"]), (0, 1))
                self.assertFalse(row["independent"])

    def test_previous_board_blocks_reuse_with_renamed_source_or_revised_annotation(self):
        old = self.grouped("old")
        candidate = self.grouped(labels=[[520, 530, "b", "8"]])
        before = self.cli(candidate, "--require-independent", "own")
        self.assertTrue(before["independent"])
        after = self.cli(candidate, "--previous", str(old))
        self.assertTrue(after["separate"])
        self.assertEqual((after["known_test_frames"], after["known_test_pixels"]), (1, 0))
        self.assertFalse(after["independent"])
        self.cli(candidate, "--previous", str(old), "--require-independent", "own", fails=True)
        other = self.grouped("other", 255-self.image, cluster="old")
        row = audit(self.records(), [other], previous=[old])["batches"][0]
        self.assertEqual((row["linked_to_test"], row["known_test_frames"]), (1, 0))
        self.assertFalse(row["independent"])

    def test_older_history_without_sources_still_blocks_known_pixels_and_groups(self):
        old = self.grouped("archived")
        prior = json.loads(old.read_text(encoding="utf-8"))
        del prior["source"]
        old.write_text(json.dumps(prior), encoding="utf-8")
        with self.assertRaises(ValueError):
            audit(self.records(), [old])
        result = audit(self.records(), [self.grouped()], previous=[old])
        self.assertEqual(result["history"], {"frames": 1, "missing_groups": 1, "missing_source": 1})
        row, = result["batches"]
        self.assertEqual((row["known_test_frames"], row["known_test_pixels"]), (1, 1))
        self.assertFalse(row["independent"])
        other = self.grouped(image=255-self.image, game="ARCHIVED")
        row, = audit(self.records(), [other], previous=[old])["batches"]
        self.assertEqual((row["linked_to_test"], row["known_test_frames"]), (1, 0))
        self.assertFalse(row["independent"])

    def test_slight_recompression_with_different_ids_and_pixels_needs_review(self):
        # Low-amplitude independent noise and a changed outer mask. Neither
        # exact frame nor crop hashes nor the recording group can link these.
        rng = np.random.default_rng(27)
        noise = rng.integers(-2, 3, self.image.shape, dtype=np.int16)
        copy = np.clip(self.image.astype(np.int16) + noise, 0, 255).astype(np.uint8)
        copy[:75] = 0
        first = self.grouped("one")
        second = self.grouped("two", copy)
        for row in audit(self.records(), [first, second])["batches"]:
            self.assertTrue(row["separate"])
            self.assertEqual((row["similar_frames"], row["shared_frames"], row["shared_crops"]), (1, 0, 0))
            self.assertFalse(row["independent"])
        row = audit(self.records(), [second], previous=[first])["batches"][0]
        self.assertEqual((row["similar_frames"], row["known_test_frames"], row["known_test_pixels"]), (1, 0, 0))
        self.assertFalse(row["independent"])

    def test_old_crop_and_batch_group_are_checked_separately_from_shared_frames(self):
        old = self.grouped("old")
        revised = 255-self.image
        revised[460:580, 440:540] = self.image[460:580, 440:540]
        candidate = self.grouped("new", revised)
        row = audit(self.records(), [candidate], previous=[old])["batches"][0]
        self.assertEqual((row["similar_frames"], row["known_test_frames"], row["known_test_pixels"]), (0, 0, 1))
        self.assertTrue(row["separate"])
        self.assertFalse(row["independent"])
        old.write_text(json.dumps(dict(json.loads(old.read_text(encoding="utf-8")), set=18)), encoding="utf-8")
        with self.assertRaises(ValueError):
            audit(self.records(), [candidate], previous=[old])

    def test_batch_view_defaults_and_repeated_boards_do_not_inflate_evidence(self):
        path = self.grouped()
        obj = json.loads(path.read_text(encoding="utf-8"))
        obj["view"] = obj["frames"][0].pop("view")
        frame = obj["frames"][0]
        obj["frames"].append(dict(frame))

        def check():
            path.write_text(json.dumps(obj), encoding="utf-8")
            return audit(self.records(), [path])["batches"][0]

        row = check()
        self.assertTrue(row["separate"])
        self.assertFalse(row["independent"])
        self.assertEqual(row["repeated_frames"], 1)
        second = obj["frames"][1]
        second["file"] = "variant.png"
        changed = self.image.copy()
        changed[:10, :10] = 0
        self.save(second["file"], changed)
        row = check()
        self.assertEqual((row["repeated_frames"], row["repeated_views"]), (0, 1))
        self.assertFalse(row["independent"])
        self.save(second["file"], 255-self.image)
        second["view"] = "opponent"
        row = check()
        self.assertEqual(row["views"], {"own": 1, "opponent": 1, "unknown": 0})
        self.assertFalse(row["independent"])
        second["view"] = "own"
        row = check()
        self.assertTrue(row["independent"])
        self.assertEqual(row["recordings"], 1)

    def test_missing_source_invalid_coordinates_and_synthetic_frames_fail(self):
        for fields in [dict(source=" "), dict(game=""), dict(synthetic=True),
                       dict(labels=[[-1, 200, "f", "?"]]), dict(labels=[[500, 300, "x", "?"]])]:
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                audit(self.records(), [self.replay(**fields)])
        with self.assertRaises(ValueError):
            audit(self.records(dict(self.row, path="../outside.png")), [self.replay()])


if __name__ == "__main__":
    unittest.main()
