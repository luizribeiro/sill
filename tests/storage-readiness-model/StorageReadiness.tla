---- MODULE StorageReadiness ----
EXTENDS Naturals
CONSTANT Fault
VARIABLES epoch, phase, age, accepted, wire, owner, client

vars == <<epoch, phase, age, accepted, wire, owner, client>>

StartupTicks == 2
MaxEpoch == 2

Init ==
    /\ epoch = 1 /\ phase = "waiting" /\ age = 0 /\ accepted = 0
    /\ wire = "idle" /\ owner = 0 /\ client = FALSE

Ack(reply) ==
    /\ phase = "waiting"
    /\ (reply = epoch \/ Fault = "stale-ack")
    /\ accepted' = reply /\ phase' = "ready"
    /\ UNCHANGED <<epoch, age, wire, owner, client>>

Tick ==
    /\ phase = "waiting" /\ age < StartupTicks
    /\ age' = age + 1
    /\ phase' = IF age' = StartupTicks /\ Fault # "no-timeout"
                THEN "failed" ELSE phase
    /\ UNCHANGED <<epoch, accepted, wire, owner, client>>

Submit ==
    /\ phase = "ready" /\ wire = "idle"
    /\ wire' = "request" /\ owner' = epoch /\ client' = TRUE
    /\ UNCHANGED <<epoch, phase, age, accepted>>

RetireClient ==
    /\ client /\ client' = FALSE
    /\ UNCHANGED <<epoch, phase, age, accepted, wire, owner>>

Publish ==
    /\ wire = "request" /\ wire' = "response"
    /\ UNCHANGED <<epoch, phase, age, accepted, owner, client>>

Drain ==
    /\ wire = "response"
    /\ wire' = "idle" /\ owner' = 0 /\ client' = FALSE
    /\ UNCHANGED <<epoch, phase, age, accepted>>

Fence ==
    /\ phase # "fenced"
    /\ phase' = "fenced" /\ accepted' = 0 /\ client' = FALSE
    /\ wire' = IF Fault = "early-clear" THEN "idle" ELSE wire
    /\ owner' = IF Fault = "early-clear" THEN 0 ELSE owner
    /\ UNCHANGED <<epoch, age>>

Offer ==
    /\ phase = "fenced" /\ wire = "idle" /\ epoch < MaxEpoch
    /\ epoch' = epoch + 1 /\ phase' = "waiting" /\ age' = 0
    /\ UNCHANGED <<accepted, wire, owner, client>>

Next ==
    \/ \E reply \in 1..epoch: Ack(reply)
    \/ Tick \/ Submit \/ RetireClient \/ Publish \/ Drain \/ Fence \/ Offer

Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

CurrentAck == phase = "ready" => accepted = epoch
PreserveOwnership ==
    /\ (wire = "idle") <=> (owner = 0)
    /\ owner # 0 => owner = epoch
    /\ client => wire # "idle" /\ phase = "ready"
KeepOwnership ==
    [][owner = 0 \/ owner' = owner \/ (wire = "response" /\ wire' = "idle")]_vars
StartupBound == phase = "waiting" => age < StartupTicks
StartupResolves == (phase = "waiting") ~> (phase # "waiting")
====
