---- MODULE StorageStartup ----
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, age, sampled, claims, service

vars == <<phase, age, sampled, claims, service>>
Deadline == 2

Init ==
    /\ phase = "pending" /\ age = 0 /\ sampled = 0
    /\ claims = 0 /\ service = FALSE

\* These are successful claims against the fixed, matching offer. A rejected
\* claim leaves the modeled state unchanged. The ACK survives service exit.
Claim ==
    /\ ~service
    /\ (claims = 0 \/ (Fault = "replacement-claim" /\ claims = 1))
    /\ claims' = claims + 1 /\ service' = TRUE
    /\ UNCHANGED <<phase, age, sampled>>

StopService ==
    /\ service /\ service' = FALSE
    /\ UNCHANGED <<phase, age, sampled, claims>>

Tick ==
    /\ age < Deadline + 1 /\ age' = age + 1
    /\ UNCHANGED <<phase, sampled, claims, service>>

Sample ==
    /\ phase = "pending"
    /\ (claims > 0 \/ age >= Deadline)
    /\ sampled' = age
    /\ phase' = IF claims > 0 /\ (age < Deadline \/ (Fault = "ties-admit" /\ age = Deadline))
                THEN "admitted" ELSE "expired"
    /\ UNCHANGED <<age, claims, service>>

Next == Claim \/ StopService \/ Tick \/ Sample
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick) /\ WF_vars(Sample)

OneClaim == claims <= 1
AdmitBeforeDeadline == phase = "admitted" => claims > 0 /\ sampled < Deadline
StableDecision == [][phase = "pending" \/ UNCHANGED phase]_vars
StartupResolves == (phase = "pending") ~> (phase # "pending")
====
