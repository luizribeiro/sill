---- MODULE StorageStartup ----
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, age, sampled, claims, service, fixed, chosen, offered, offered_at, host_success

vars == <<phase, age, sampled, claims, service, fixed, chosen, offered, offered_at, host_success>>
selection == <<fixed, chosen, offered, offered_at, host_success>>
Deadline == 2

Init ==
    /\ phase = "pending" /\ age = 0 /\ sampled = 0
    /\ claims = 0 /\ service = FALSE
    /\ fixed \in BOOLEAN /\ chosen = 0 /\ offered_at = 0
    /\ offered = IF fixed THEN 1 ELSE 0
    /\ host_success = FALSE

Select(image) ==
    /\ ~fixed /\ chosen = 0
    /\ chosen' = image
    /\ UNCHANGED <<phase, age, sampled, claims, service, fixed, offered, offered_at, host_success>>

Offer ==
    /\ phase = "pending" /\ offered = 0 /\ chosen # 0
    /\ (age < Deadline \/ Fault = "late-offer")
    /\ offered' = chosen /\ offered_at' = age
    /\ UNCHANGED <<phase, age, sampled, claims, service, fixed, chosen, host_success>>

Confirm ==
    /\ ~fixed /\ ~host_success
    /\ (phase = "admitted" \/ (Fault = "early-reply" /\ claims > 0))
    /\ host_success' = TRUE
    /\ UNCHANGED <<phase, age, sampled, claims, service, fixed, chosen, offered, offered_at>>

\* These are successful claims against the published matching offer. A rejected
\* claim leaves the modeled state unchanged. The ACK survives service exit.
Claim ==
    /\ ~service /\ offered # 0
    /\ (claims = 0 \/ (Fault = "replacement-claim" /\ claims = 1))
    /\ claims' = claims + 1 /\ service' = TRUE
    /\ UNCHANGED <<phase, age, sampled, selection>>

StopService ==
    /\ service /\ service' = FALSE
    /\ UNCHANGED <<phase, age, sampled, claims, selection>>

Tick ==
    /\ age < Deadline + 1 /\ age' = age + 1
    /\ UNCHANGED <<phase, sampled, claims, service, selection>>

Sample ==
    /\ phase = "pending"
    /\ (claims > 0 \/ age >= Deadline)
    /\ sampled' = age
    /\ phase' = IF claims > 0 /\ (age < Deadline \/ (Fault = "ties-admit" /\ age = Deadline))
                THEN "admitted" ELSE "expired"
    /\ UNCHANGED <<age, claims, service, selection>>

Next ==
    \/ \E image \in {1, 2}: Select(image)
    \/ Offer \/ Claim \/ StopService \/ Tick \/ Sample \/ Confirm
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick) /\ WF_vars(Sample)

OneClaim == claims <= 1
OfferBeforeDeadline == offered # 0 => offered_at < Deadline
OfferMatchesSelection == ~fixed /\ offered # 0 => offered = chosen
OneImage == [][(chosen = 0 \/ UNCHANGED chosen) /\ (offered = 0 \/ UNCHANGED offered)]_vars
ReplyAfterAdmission == host_success => phase = "admitted"
AdmitBeforeDeadline == phase = "admitted" => claims > 0 /\ sampled < Deadline
StableDecision == [][phase = "pending" \/ UNCHANGED phase]_vars
StartupResolves == (phase = "pending") ~> (phase # "pending")
====
