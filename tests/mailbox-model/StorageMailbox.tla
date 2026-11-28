---- MODULE StorageMailbox ----
EXTENDS Naturals
CONSTANT EarlyReuse
VARIABLES submitted, frontend, wire, header, driver, payload, stale

vars == <<submitted, frontend, wire, header, driver, payload, stale>>

\* Three unique tickets under sequential consistency. Reset and expiry retire
\* the frontend. Driver I/O may stall indefinitely. Physical writes and rollback
\* are outside the model. The payload records the ticket that produced a result.
Init ==
    /\ submitted = 0 /\ frontend = 0 /\ wire = "idle"
    /\ header = 0 /\ driver = 0 /\ payload = 0 /\ stale = FALSE

Submit ==
    /\ frontend = 0 /\ submitted < 3
    /\ (wire = "idle" \/ EarlyReuse)
    /\ submitted' = submitted + 1
    /\ frontend' = submitted' /\ header' = submitted' /\ wire' = "request"
    /\ UNCHANGED <<driver, payload, stale>>

Acquire ==
    /\ wire = "request" /\ driver = 0
    /\ driver' = header
    /\ UNCHANGED <<submitted, frontend, wire, header, payload, stale>>

RetireFrontend ==
    /\ frontend # 0
    /\ frontend' = 0
    /\ UNCHANGED <<submitted, wire, header, driver, payload, stale>>

Publish ==
    /\ wire = "request" /\ driver # 0
    /\ wire' = "response" /\ payload' = driver /\ driver' = 0
    /\ UNCHANGED <<submitted, frontend, header, stale>>

Drain ==
    /\ wire = "response"
    /\ stale' = (stale \/ (frontend = header /\ payload # frontend))
    /\ frontend' = 0 /\ wire' = "idle" /\ header' = 0 /\ payload' = 0
    /\ UNCHANGED <<submitted, driver>>

Next == Submit \/ Acquire \/ RetireFrontend \/ Publish \/ Drain
Spec == Init /\ [][Next]_vars
NoStaleSuccess == ~stale
====
