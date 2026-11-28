#!/usr/bin/env python3
"""Project TLC's safe action-labelled DOT graph onto synchronous host calls."""

import collections
import itertools
import re
import sys
from pathlib import Path

nodes = {}
edges = collections.defaultdict(list)
for line in Path(sys.argv[1]).read_text().splitlines():
    if edge := re.fullmatch(r'(-?\d+) -> (-?\d+) \[label="(\w+)".*', line):
        start, end, action = edge.groups()
        edges[start].append((action, end))
    elif node := re.fullmatch(r'(-?\d+) \[label="(.*)"(?:,style = filled)?\];?', line):
        ident, label = node.groups()
        assert ident not in nodes
        nodes[ident] = dict(re.findall(r'(\w+) = (\d+|FALSE|TRUE|\\"\w+\\")', label))
    elif line not in {
        "strict digraph DiskGraph {", "nodesep=0.35;", "subgraph cluster_graph {",
        'color="white";', "}",
    } and not re.fullmatch(r'\{rank = same; (?:-?\d+;)+\}', line):
        raise ValueError(f"unrecognized TLC DOT record: {line}")
variables = {"submitted", "frontend", "wire", "header", "driver", "payload", "stale"}
assert nodes and all(node.keys() == variables for node in nodes.values())
for start, outgoing in edges.items():
    assert start in nodes and all(end in nodes for _, end in outgoing)
initial, = (ident for ident, node in nodes.items() if node["submitted"] == "0")


def replays(state, schedule):
    if not edges[state]:
        assert nodes[state]["submitted"] == "3"
        yield schedule
    for action, target in edges[state]:
        if action == "Acquire":
            # Driver::poll is synchronous. Keep only adjacent Acquire; Publish.
            target, = (end for following, end in edges[target] if following == "Publish")
            action = "DriverPoll"
        assert action in {"Submit", "RetireFrontend", "DriverPoll", "Drain"}
        yield from replays(target, schedule + [(action, target)])


schedules = list(replays(initial, [("Init", initial)]))
stages = [
    ("Submit", "DriverPoll", "Drain"),
    ("Submit", "RetireFrontend", "DriverPoll", "Drain"),
    ("Submit", "DriverPoll", "RetireFrontend", "Drain"),
]
expected = {("Init",) + a + b + c for a, b, c in itertools.product(stages, repeat=3)}
observed = [tuple(action for action, _ in schedule) for schedule in schedules]
assert len(observed) == len(expected) and set(observed) == expected, (
    "TLC graph must yield all 27 distinct three-ticket action schedules"
)
for schedule in schedules:
    for action, state in schedule:
        node = nodes[state]
        assert node["driver"] == "0" and node["stale"] == "FALSE"
        print(action, node["submitted"], node["frontend"], node["wire"].strip('\\"'),
              node["header"], node["payload"])
    print()
print(f"{len(schedules)} complete projected TLC traces", file=sys.stderr)
