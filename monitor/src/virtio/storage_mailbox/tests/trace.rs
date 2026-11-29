use super::*;
use std::{env, fs, ptr::NonNull};

#[test]
fn replays_tlc_mailbox_traces() {
    let schedules = fs::read_to_string(env::var_os("SILL_MAILBOX_TRACES").unwrap()).unwrap();
    assert_eq!(schedules.trim().split("\n\n").count(), 27);
    for (trace, schedule) in schedules.trim().split("\n\n").enumerate() {
        let memory = MailboxMemory::new();
        let mut monitor = Mailbox::new(&memory);
        // SAFETY: The mapping outlives both endpoints. Each action runs to completion
        // before the other endpoint or the observer accesses the mapping.
        let (driver, volume, mut backing) = unsafe {
            crate::backend::connect_with_backing(NonNull::from(&memory).cast(), MAILBOX_SIZE)
        };
        let mut driver = driver.bind_attachment(None, volume).unwrap();
        let mut result = [0; DATA_LEN];
        for line in schedule.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            let [action, issued, frontend, phase, header, response] = fields[..] else {
                panic!("invalid trace row: {line}");
            };
            let parse = |n: &str| n.parse::<u64>().unwrap();
            let was_live = monitor.pending.is_some_and(|entry| !entry.canceled);
            let previous = monitor.last_ticket;
            result.fill(0xff);
            match action {
                "Init" => {}
                "Submit" => {
                    let ticket = parse(issued);
                    let within_volume = ((ticket - 1) % 2) * DATA_LEN as u64;
                    backing
                        .write(within_volume, &[ticket as u8; DATA_LEN])
                        .unwrap();
                    monitor.submit(read_sector(within_volume), None).unwrap();
                }
                "RetireFrontend" => monitor.cancel(),
                "DriverPoll" => assert!(driver.poll()),
                "Drain" if was_live => {
                    assert_eq!(monitor.poll(&mut result), Ok(Poll::Read(DATA_LEN)));
                    assert_eq!(result, [previous as u8; DATA_LEN]);
                }
                "Drain" => {
                    assert_eq!(monitor.poll(&mut result), Ok(Poll::Canceled));
                    assert_eq!(result, [0xff; DATA_LEN]);
                }
                _ => panic!("unknown action: {action}"),
            }

            let snapshot = |monitor: &Mailbox<'_>| {
                (
                    monitor.state(),
                    monitor.last_ticket,
                    monitor.shared.header(),
                    monitor.pending.map(|entry| (entry.header, entry.canceled)),
                )
            };
            let before = snapshot(&monitor);
            let actual_phase = match before.0 {
                IDLE => "idle",
                REQUEST => "request",
                RESPONSE => "response",
                other => panic!("unexpected phase {other}"),
            };
            assert_eq!(actual_phase, phase, "trace {trace}: {line}");
            let live = monitor.pending.filter(|entry| !entry.canceled);
            assert_eq!(live.map_or(0, |entry| entry.header.ticket), parse(frontend));
            assert_eq!(monitor.last_ticket, parse(issued));
            if actual_phase != "idle" {
                assert_eq!(memory.header().ticket, parse(header));
                assert_eq!(monitor.pending.unwrap().header.ticket, parse(header));
            } else {
                assert!(monitor.pending.is_none());
            }
            if actual_phase == "response" {
                memory.read_payload(&mut result);
                assert_eq!(
                    result,
                    [parse(response) as u8; DATA_LEN],
                    "response provenance differs from TLC at trace {trace}: {line}"
                );
            }
            if actual_phase != "idle" {
                assert_eq!(monitor.submit(read_sector(0), None), Err(Error::Busy));
                assert_eq!(snapshot(&monitor), before);
                if actual_phase == "response" {
                    let mut after = [0; DATA_LEN];
                    memory.read_payload(&mut after);
                    assert_eq!(after, result);
                }
            }
        }
    }
}
