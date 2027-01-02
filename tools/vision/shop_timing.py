"""仅统计本机单局日志中独立发布的商店快读变化与商店浮层绘制回执。

整盘首读和并入整盘的补字不计入。快读时钟从探测开始，补字另从任务提交开始。
终点是本机商店图层更新，不等于显示器已呈现、玩家看到或已经购买。
复用像素和无回执不计入绘制延迟。实际漏读和迟到请用独立标注与 event_report.py 核对。
"""
import argparse
import json
from pathlib import Path
import sys

from event_report import distribution, unique_fields


def natural(value, maximum=86_400_000):
    return type(value) is int and 0 <= value <= maximum


def summarize(lines, budget_ms=None):
    counts = dict(probes=0, unknownSlots=0, emptySlots=0, unassessed=0,
                  arrivals=0, targetSlots=0, reused=0, unmatchedReceipts=0,
                  discontinuities=0, malformed=0, directArrivals=0,
                  supplementArrivals=0, unknownSourceArrivals=0)
    reads, paints, after_read = [], [], []
    direct, supplemented, waits = [], [], []
    pending = None
    for line in lines:
        try:
            row = json.loads(line, object_pairs_hook=unique_fields)
            if not isinstance(row, dict):
                raise ValueError
            kind = row.get("kind")
            serial = row.get("serial")
            if row.get("dropped", 0):
                counts["discontinuities"] += 1
                pending = None
            if kind in ("start", "gap", "end", "limit"):
                pending = None
                continue
            if kind == "board" and pending and serial != pending[0]:
                pending = None
            if kind not in ("shop", "shopPaint"):
                continue
            data = row.get("data")
            if not isinstance(data, dict) or not natural(serial, 2**64 - 1):
                raise ValueError
            if kind == "shop":
                pending = None
                slots, empty = data.get("slots"), data.get("empty")
                if not isinstance(slots, list) or len(slots) != 5:
                    raise ValueError
                if "watchMask" not in data or empty is None:
                    # Older logs did not distinguish an empty card from a
                    # missing label. Never infer either from null alone.
                    counts["unassessed"] += 1
                    continue
                if not isinstance(empty, list) or len(empty) != 5 or any(
                    type(blank) is not bool or (card is not None and
                    (blank or not isinstance(card, str) or not card))
                    for card, blank in zip(slots, empty)
                ):
                    raise ValueError
                expected, read = data["watchMask"], data.get("readMs")
                # Missing in older logs, null for native direct reads, and a
                # nonnegative duration (including zero) for a consumed reply.
                known_source = "supplementMs" in data
                wait = data.get("supplementMs")
                if (wait is not None and not natural(wait)) or not natural(read) or (expected is not None and (
                    not natural(expected, 31) or any(
                        card is None and expected & (1 << i) for i, card in enumerate(slots)
                    )
                )):
                    raise ValueError
                counts["probes"] += 1
                counts["emptySlots"] += sum(empty)
                counts["unknownSlots"] += slots.count(None) - sum(empty)
                if expected is None:
                    counts["unassessed"] += 1
                elif expected:
                    counts["arrivals"] += 1
                    counts["targetSlots"] += expected.bit_count()
                    reads.append(read)
                    if not known_source:
                        counts["unknownSourceArrivals"] += 1
                    elif wait is None:
                        counts["directArrivals"] += 1
                    else:
                        counts["supplementArrivals"] += 1
                        waits.append(wait)
                    pending = (serial, expected, read, known_source, wait)
                continue

            mask, ms, reused = data.get("mask"), data.get("paintMs"), data.get("reused")
            if not natural(mask, 31) or not mask or type(reused) is not bool:
                raise ValueError
            if not pending or pending[:2] != (serial, mask):
                counts["unmatchedReceipts"] += 1
                continue
            if reused and ms is None:
                counts["reused"] += 1
            elif not reused and natural(ms) and ms >= pending[2]:
                paints.append(ms)
                after_read.append(ms - pending[2])
                if pending[3]:
                    if pending[4] is None:
                        direct.append(ms)
                    else:
                        supplemented.append(pending[4] + ms)
            else:
                raise ValueError
            pending = None
        except (ValueError, RecursionError):
            counts["malformed"] += 1
            pending = None
    counts["noReceipt"] = counts["arrivals"] - len(paints) - counts["reused"]
    result = dict(counts, scope="standalone_changed_shop_probes", endpoint="native_shop_layer",
                  includesFullBoard=False,
                  readMs=distribution(reads), probeToPaintMs=distribution(paints),
                  readToPaintMs=distribution(after_read), directToPaintMs=distribution(direct),
                  supplementWaitMs=distribution(waits), supplementToPaintMs=distribution(supplemented))
    if budget_ms is not None:
        result.update(budgetMs=budget_ms, overBudget=sum(ms > budget_ms for ms in paints),
                      directOverBudget=sum(ms > budget_ms for ms in direct),
                      supplementOverBudget=sum(ms > budget_ms for ms in supplemented))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", required=True, help="单局 JSONL 文件，或 - 从标准输入读取")
    parser.add_argument("--budget-ms", type=int, help="可选的本机绘制耗时参考值")
    args = parser.parse_args()
    if args.budget_ms is not None and not 1 <= args.budget_ms <= 86_400_000:
        parser.error("耗时参考值必须为 1 到 86400000 毫秒")
    try:
        if args.records == "-":
            result = summarize(sys.stdin, args.budget_ms)
        else:
            with Path(args.records).open(encoding="utf-8-sig") as file:
                result = summarize(file, args.budget_ms)
    except (OSError, UnicodeError):
        parser.error("无法读取本机 UTF-8 诊断文件")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
