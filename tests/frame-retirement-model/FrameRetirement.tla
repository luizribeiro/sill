---- MODULE FrameRetirement ----
CONSTANTS AllowDma, EarlyRelease, SkipZero

None == <<"none", 0>>
Identities == {<<"driver", 1>>, <<"application", 1>>, <<"driver", 2>>}
VARIABLES phase, owner, seen, cpu, dma, borrow, data

vars == <<phase, owner, seen, cpu, dma, borrow, data>>

Init ==
    /\ phase = "free" /\ owner = None /\ seen = {}
    /\ cpu = None /\ dma = None /\ borrow = None /\ data = None

Reserve ==
    \E id \in Identities \ seen:
        /\ phase = "free"
        /\ phase' = "reserved" /\ owner' = id /\ seen' = seen \cup {id}
        /\ UNCHANGED <<cpu, dma, borrow, data>>

Zero ==
    /\ phase = "reserved"
    /\ cpu = None /\ dma = None /\ borrow = None
    /\ data' = None
    /\ UNCHANGED <<phase, owner, seen, cpu, dma, borrow>>

Map ==
    /\ phase = "reserved"
    /\ (data = None \/ SkipZero)
    /\ phase' = "mapped"
    /\ UNCHANGED <<owner, seen, cpu, dma, borrow, data>>

FillTranslation ==
    /\ phase = "mapped" /\ cpu = None
    /\ cpu' = owner
    /\ UNCHANGED <<phase, owner, seen, dma, borrow, data>>

AcquireDma ==
    /\ AllowDma /\ phase = "mapped" /\ dma = None
    /\ dma' = owner
    /\ UNCHANGED <<phase, owner, seen, cpu, borrow, data>>

AcquireBorrow ==
    /\ phase = "mapped" /\ borrow = None
    /\ borrow' = owner
    /\ UNCHANGED <<phase, owner, seen, cpu, dma, data>>

Write ==
    \E writer \in ({cpu, dma, borrow} \ {None}):
        /\ data' = writer
        /\ UNCHANGED <<phase, owner, seen, cpu, dma, borrow>>

Unmap ==
    /\ phase = "mapped"
    /\ phase' = "retiring"
    /\ UNCHANGED <<owner, seen, cpu, dma, borrow, data>>

RevokeCpu ==
    /\ phase = "retiring" /\ cpu # None
    /\ cpu' = None
    /\ UNCHANGED <<phase, owner, seen, dma, borrow, data>>

ReleaseDma ==
    /\ dma # None
    /\ dma' = None
    /\ UNCHANGED <<phase, owner, seen, cpu, borrow, data>>

ReleaseBorrow ==
    /\ borrow # None
    /\ borrow' = None
    /\ UNCHANGED <<phase, owner, seen, cpu, dma, data>>

ScrubRetired ==
    /\ phase = "retiring"
    /\ cpu = None /\ dma = None /\ borrow = None
    /\ data' = None
    /\ UNCHANGED <<phase, owner, seen, cpu, dma, borrow>>

Free ==
    /\ phase = "retiring"
    /\ (cpu = None \/ EarlyRelease = "cpu")
    /\ (dma = None \/ EarlyRelease = "dma") /\ borrow = None
    /\ phase' = "free" /\ owner' = None
    /\ UNCHANGED <<seen, cpu, dma, borrow, data>>

Next ==
    Reserve \/ Zero \/ Map \/ FillTranslation \/ AcquireDma \/ AcquireBorrow
    \/ Write \/ Unmap \/ RevokeCpu \/ ReleaseDma \/ ReleaseBorrow \/ ScrubRetired \/ Free

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ phase \in {"free", "reserved", "mapped", "retiring"}
    /\ seen \subseteq Identities
    /\ owner \in seen \cup {None}
    /\ (phase = "free") <=> (owner = None)
    /\ {cpu, dma, borrow, data} \subseteq seen \cup {None}
    /\ AllowDma \/ dma = None

ReferencesOwned ==
    {cpu, dma, borrow} \subseteq
        IF phase \in {"mapped", "retiring"} THEN {owner, None} ELSE {None}

DataIsolated == phase = "mapped" => data \in {owner, None}
====
