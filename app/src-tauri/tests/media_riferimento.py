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


def windows(data):
    """HRV: finestre [inizio, fine, valore o null]; il punto sta a metà."""
    tracts, before = [], None
    for start, end, value in data["finestre"]:
        middle = (start + end) // 2
        if value is None or not data["inizio"] <= middle <= data["fine"]:
            continue
        if overlaps(data["non_validi"], start, end):
            before = None
            continue
        if (
            before is None
            or middle - before > 301 * SECOND
            or overlaps(data["interruzioni"], before, middle)
        ):
            tracts.append([])
        tracts[-1].append((middle, value))
        before = middle
    side = data["lato"]
    out = []
    for tract in tracts:
        means = []
        for i, (middle, _) in enumerate(tract):
            near = [v for j, (_, v) in enumerate(tract) if abs(i - j) <= side]
            means.append([middle // 1_000_000, sum(near) / len(near)])
        out.append(means)
    return out


def reduce(tracts, data):
    """Per il disegno: di ogni colonna la prima ora, il minimo e il massimo."""
    first, last = data["inizio"] // 1_000_000, data["fine"] // 1_000_000
    columns = data["colonne"]
    out = []
    for tract in tracts:
        groups = {}
        for ms, mean in tract:
            column = min((ms - first) * columns // (last - first), columns - 1)
            groups.setdefault(column, []).append((ms, mean))
        out.append(
            [
                [g[0][0], min(m for _, m in g), max(m for _, m in g)]
                for g in groups.values()
            ]
        )
    return out


data = json.load(sys.stdin)
result = windows(data) if "finestre" in data else points(data)
json.dump(reduce(result, data) if "colonne" in data else result, sys.stdout)
