---- MODULE SharedCpuTrace ----
EXTENDS FrameRetirement, Naturals

VARIABLES step, requested
traceVars == <<vars, step, requested>>
OldLease == <<"application", 1>>
PeerLease == <<"driver", 2>>

Start == Init /\ step = 0 /\ requested = FALSE
Advance(at, to) == step = at /\ step' = to /\ UNCHANGED requested

ReserveOld == Advance(0, 1) /\ Reserve /\ owner' = OldLease
MapOld == Advance(1, 2) /\ Map
TranslateOld == Advance(2, 3) /\ FillTranslation
Dirty == Advance(3, 4) /\ Write
Detach == Advance(4, 5) /\ Unmap

Ask(at, to, token) ==
    /\ step = at /\ step' = to /\ requested' = token /\ UNCHANGED vars

AskDriver == Ask(5, 6, cpu # None) /\ phase = "retiring"
AskPeer == Ask(5, 6, FALSE) /\ phase = "retiring"
RetryDriver == Ask(8, 10, cpu # None) /\ phase = "retiring"

Finish(at) == step = at /\ step' = 7 /\ requested' = FALSE
Observe == IF requested THEN RevokeCpu ELSE UNCHANGED vars

Cpuid == Finish(6) /\ Observe
Hlt == Finish(6) /\ Observe
Interrupt == Finish(6) /\ UNCHANGED vars
NestedFault == Finish(6) /\ UNCHANGED vars
Shutdown == Finish(6) /\ UNCHANGED vars
NoEntry == Finish(6) /\ UNCHANGED vars
RetryCpuid == Finish(10) /\ Observe

PendingScrub == Advance(7, 8) /\ cpu # None /\ UNCHANGED vars
PeerWhilePending == Advance(8, 12) /\ UNCHANGED vars
CleanRetired == Advance(7, 9) /\ ScrubRetired
FreeScrubbed == Advance(9, 11) /\ Free /\ data = None
ReservePeer == Advance(11, 13) /\ Reserve /\ owner' = PeerLease
MapPeer == Advance(13, 14) /\ Map

TraceNext ==
    ReserveOld \/ MapOld \/ TranslateOld \/ Dirty \/ Detach
    \/ AskDriver \/ AskPeer \/ Cpuid \/ Hlt \/ Interrupt \/ NestedFault \/ Shutdown \/ NoEntry
    \/ PendingScrub \/ PeerWhilePending \/ RetryDriver \/ RetryCpuid
    \/ CleanRetired \/ FreeScrubbed \/ ReservePeer \/ MapPeer

TraceSpec == Start /\ [][TraceNext]_traceVars
SerialCpuOnly == /\ dma = None /\ borrow = None
                 /\ requested => phase = "retiring" /\ cpu = OldLease
====
