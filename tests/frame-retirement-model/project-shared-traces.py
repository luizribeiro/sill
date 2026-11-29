from collections import defaultdict
from itertools import product
from pathlib import Path
import re
import sys

FOLDED = {"ReserveOld", "MapOld", "TranslateOld", "CleanRetired", "ReservePeer"}
VISIBLE = {"PendingScrub": "Scrub", "FreeScrubbed": "Scrub",
           "PeerWhilePending": "PeerProbe", "MapPeer": "PeerProbe"}
START = ("Dirty", "Detach")
EXITS = ("Cpuid", "Hlt", "Interrupt", "NestedFault", "Shutdown", "NoEntry")
NONE = '<<"none", 0>>'


def graph(path):
    nodes, edges = {}, defaultdict(list)
    for line in path.read_text().splitlines():
        if edge := re.fullmatch(r'(-?\d+) -> (-?\d+) \[label="(\w+)".*', line):
            start, end, action = edge.groups()
            edges[start].append((action, end))
        elif node := re.fullmatch(r'(-?\d+) \[label="(.*)"(?:,style = filled)?\];?', line):
            ident, label = node.groups()
            fields = [row.split(" = ", 1) for row in label.replace(r'\"', '"').split(r'\n')]
            nodes[ident] = {key.split()[-1]: value for key, value in fields}
    assert all(start in nodes and all(end in nodes for _, end in arcs)
               for start, arcs in edges.items())
    return nodes, edges


def replays(nodes, edges, state, history):
    if not edges[state]:
        assert nodes[state]["step"] in {"12", "14"}
        yield [(VISIBLE.get(action, action), nodes[target])
               for action, target in history if action not in FOLDED]
    for action, target in edges[state]:
        assert len(history) < 18, "unexpected cycle or trace expansion"
        yield from replays(nodes, edges, target, history + [(action, target)])


def expected_schedules():
    schedules = set()
    for request, exit_code in product(("AskDriver", "AskPeer"), EXITS):
        first = START + (request, exit_code, "Scrub")
        schedules.add(first + ("PeerProbe",))
        if request != "AskDriver" or exit_code not in ("Cpuid", "Hlt"):
            schedules.add(first + ("RetryDriver", "RetryCpuid", "Scrub", "PeerProbe"))
    return schedules


def snapshot(action, node):
    phase = node["phase"].strip('"')
    cpu_pending = phase == "retiring" and node["cpu"] != NONE
    dirty = node["data"] != NONE
    reused = phase == "mapped" and node["owner"] == '<<"driver", 2>>'
    assert node["borrow"] == node["dma"] == NONE
    return f"{action} {phase} {int(cpu_pending)} {int(node['requested'] == 'TRUE')} {int(dirty)} {int(reused)}\n"


def main(graph_path, output):
    nodes, edges = graph(graph_path)
    initial, = (ident for ident, node in nodes.items() if node["step"] == "0")
    schedules = list(replays(nodes, edges, initial, []))
    keys = [tuple(action for action, _ in trace) for trace in schedules]
    assert len(keys) == len(set(keys)) and set(keys) == expected_schedules()
    output.mkdir()
    for index, trace in enumerate(schedules):
        (output / f"{index:02}.trace").write_text("".join(snapshot(*event) for event in trace))
    print(f"{len(schedules)} complete projected TLC traces")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
