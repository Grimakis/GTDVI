"""Print an optimal LCD_PHRASES definition for the prototype. Requires highspy."""
from collections import defaultdict
import re

import build
import highspy


def messages():
    """Collect the actual bytes presented to the assembler after LCD padding."""
    rows = []
    pack = build.pack_message

    def trace(row):
        rows.append(row)
        return pack(row)

    build.pack_message = trace
    try:
        build.image()
    finally:
        build.pack_message = pack
    return rows


def optimize(rows):
    occurrences = defaultdict(list)
    for r, row in enumerate(rows):
        for run in re.finditer(rb'[ -~]+', row):
            for i in range(run.start(), run.end()):
                for j in range(i + 2, run.end() + 1):
                    occurrences[row[i:j]].append((r, i))

    model = highspy.Highs()
    model.setOptionValue("mip_rel_gap", 0.0)
    model.setOptionValue("threads", 4)
    model.setOptionValue("output_flag", False)
    words = {}
    cover = defaultdict(list)
    for word, places in occurrences.items():
        n = len(word)
        # Lengths 2..5 are indexed by arithmetic. Only longer words
        # pay for an offset. Never count a match across a padding code.
        cost = n + (n > 5)
        if (n - 1) * len(places) <= cost:
            continue
        selected = words[word] = model.addBinary(obj=cost)
        for r, i in places:
            # For fixed word choices the non-overlapping interval problem
            # has an integral optimum. Check the result with the real packer.
            used = model.addVariable(ub=1, obj=1 - n)
            model.addConstr(used <= selected)
            for p in range(i, i + n):
                cover[r, p].append(used)
    for uses in cover.values():
        if len(uses) > 1:
            model.addConstr(model.qsum(uses) <= 1)
    model.addConstr(model.qsum(words.values()) <= 87)
    # Keep the entire long-word table within byte offsets.
    model.addConstr(model.qsum(len(w) * x for w, x in words.items() if len(w) > 5) <= 256)
    model.run()
    assert model.getModelStatus() == highspy.HighsModelStatus.kOptimal
    selected = (w for w, x in words.items() if model.val(x) > 0.5)
    phrases = tuple(sorted(selected, key=lambda w: (len(w), w)))
    build.LCD_PHRASES = phrases
    size = sum(len(build.pack_message(row)) for row in rows)
    size += sum(len(w) + (len(w) > 5) for w in phrases)
    assert size == round(model.getObjectiveValue()) + sum(map(len, rows))
    print(f"# {size} bytes including offsets and phrase data")
    print("LCD_PHRASES = (")
    for i in range(0, len(phrases), 6):
        print("    " + ", ".join(map(repr, phrases[i:i+6])) + ",")
    print(")")


if __name__ == "__main__":
    optimize(messages())
