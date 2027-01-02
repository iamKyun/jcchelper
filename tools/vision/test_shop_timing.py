"""Synthetic, anonymous fast-shop records only."""
import json
import unittest

from shop_timing import summarize


def event(kind, serial, **data):
    return json.dumps(dict(kind=kind, serial=serial, data=data))


def probe(serial, mask=5, **extra):
    return event("shop", serial, slots=["100", None, "100", None, "200"],
                 empty=[False, True, False, False, False], watchMask=mask, readMs=8, **extra)


def paint(serial, ms=40, mask=5):
    return event("shopPaint", serial, mask=mask, paintMs=ms, reused=ms is None)


class ShopTiming(unittest.TestCase):
    def test_full_board_and_coach_events_cannot_supply_a_shop_receipt(self):
        board = event("board", 1, shop=["100", None, None, None, None], gold=50)
        hud = event("hud", 1, shown=True, offer={"buy":True, "mask":1})
        stats = summarize([board, hud, paint(1), probe(2), event("hud", 2, shown=True)])
        self.assertEqual(stats["scope"], "standalone_changed_shop_probes")
        self.assertFalse(stats["includesFullBoard"])
        self.assertEqual(stats["endpoint"], "native_shop_layer")
        self.assertEqual((stats["arrivals"], stats["noReceipt"], stats["unmatchedReceipts"]), (1, 1, 1))
        self.assertEqual(stats["probeToPaintMs"]["n"], 0)

    def test_accepted_supplements_include_wait_but_keep_original_probe_clock(self):
        stats = summarize([
            probe(1), paint(1, 12),
            probe(2, supplementMs=None), paint(2, 31),
            probe(3, supplementMs=110), paint(3, 13),
            probe(4, supplementMs=0), paint(4, 15),
            probe(5, supplementMs=39), paint(5, None),
            probe(6, supplementMs=205), event("gap", 6), paint(6, 20),
        ], budget_ms=100)
        self.assertEqual(stats["probeToPaintMs"], {"n": 4, "p50": 13, "p95": 31})
        self.assertEqual(stats["directToPaintMs"], {"n": 1, "p50": 31, "p95": 31})
        self.assertEqual(stats["supplementToPaintMs"], {"n": 2, "p50": 15, "p95": 123})
        self.assertEqual(stats["supplementWaitMs"], {"n": 4, "p50": 39, "p95": 205})
        self.assertEqual((stats["directArrivals"], stats["supplementArrivals"],
                          stats["unknownSourceArrivals"]), (1, 4, 1))
        self.assertEqual((stats["overBudget"], stats["directOverBudget"], stats["supplementOverBudget"]),
                         (0, 0, 1))
        self.assertEqual((stats["noReceipt"], stats["reused"], stats["unmatchedReceipts"]), (1, 1, 1))

    def test_corrupt_supplement_wait_is_not_a_direct_measurement(self):
        stats = summarize([probe(i, supplementMs=v) for i, v in enumerate([-1, True, "15", 1.5])])
        self.assertEqual((stats["malformed"], stats["arrivals"]), (4, 0))

    def test_duplicate_slots_multiple_paints_and_reused_pixels(self):
        data = summarize([probe(1), paint(1), paint(1), probe(2), paint(2, None),
                          probe(3), paint(3, 100)], budget_ms=40)
        self.assertEqual((data["arrivals"], data["targetSlots"]), (3, 6))
        self.assertEqual((data["reused"], data["noReceipt"]), (1, 0))
        self.assertEqual(data["unmatchedReceipts"], 1)
        self.assertEqual(data["overBudget"], 1)
        self.assertEqual(data["probeToPaintMs"], {"n": 2, "p50": 40, "p95": 100})
        self.assertEqual(data["readToPaintMs"]["p50"], 32)

    def test_only_current_receipts_apply_and_missing_evidence_has_no_time(self):
        dropped = json.loads(paint(3))
        dropped["dropped"] = 1
        data = summarize([probe(1), probe(2), paint(1), event("gap", 2), paint(2),
                          probe(3), json.dumps(dropped), probe(4), paint(4, mask=1),
                          event("board", 5), paint(4), probe(6), event("end", 6), paint(6)])
        self.assertEqual(data["noReceipt"], 5)
        self.assertEqual(data["discontinuities"], 1)
        self.assertEqual(data["unmatchedReceipts"], 6)
        self.assertEqual(data["probeToPaintMs"], {"n": 0, "p50": None, "p95": None})
        self.assertNotIn("overBudget", data)

    def test_empty_unknown_and_old_format_are_not_misses_or_buys(self):
        old = event("shop", 1, slots=["private_name", None, None, None, None], readMs=2)
        data = summarize([old, probe(2, None), probe(3, 0), event("hud", 3, shown=True)])
        self.assertEqual((data["emptySlots"], data["unknownSlots"]), (2, 2))
        self.assertEqual(data["unassessed"], 2)
        self.assertEqual(data["arrivals"], 0)
        self.assertNotIn("private_name", json.dumps(data))

    def test_invalid_inputs_cannot_create_a_measurement(self):
        data = summarize([probe(1, 2), probe(2, 32), probe(3, True), probe(4), paint(4, 1),
                          probe(5), "broken", paint(5), '{"kind":"shop","kind":"shopPaint"}'])
        self.assertEqual(data["malformed"], 6)
        self.assertEqual(data["noReceipt"], 2)
        self.assertEqual(data["probeToPaintMs"]["n"], 0)


if __name__ == "__main__":
    unittest.main()
