"""Calcolo di riferimento delle medie mobili, scritto dalla regola e non dal codice Rust.

Solo libreria standard: legge i dati sintetici del test da stdin, scrive i tratti
attesi come [ms, media]. Volutamente ingenuo (quadratico).
"""

import json
import sys

SECOND = 1_000_000_000


def overlaps(spans, start, end):
    return any(s < end and e > start for s, e in spans)


def points(data):
    """Battito e R-R: punti [ns, valore, segmento]."""
    tracts, before = [], None
    for ns, value, segment in data["punti"]:
        if any(s <= ns < e for s, e in data["non_validi"]):
            before = None
            continue
        if (
            before is None
            or segment != before[1]
            or ns - before[0] > 4 * SECOND
            or any(before[0] < s <= ns for s, _ in data["non_validi"])
        ):
            tracts.append([])
        tracts[-1].append((ns, value))
        before = (ns, segment)
    half = data["meta_ns"]
    out = []
    for tract in tracts:
        means = []
        for ns, _ in tract:
            near = [v for t, v in tract if abs(t - ns) <= half]
            means.append([ns // 1_000_000, sum(near) / len(near)])
        out.append(means)
    return out


json.dump(points(json.load(sys.stdin)), sys.stdout)
