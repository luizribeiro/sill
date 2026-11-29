const APPLICATION: &[u8] = b"sill.demand.app-pages=";
const TOTAL: &[u8] = b"sill.demand.total-pages=";

pub(crate) fn app_backing_limit(
    arguments: &[u8],
    enabled: bool,
    full_guest: usize,
    applications: usize,
) -> usize {
    let app = page_count(arguments, APPLICATION);
    let total = page_count(arguments, TOTAL);
    assert!(
        enabled || (app.is_none() && total.is_none()),
        "guest backing limits require sill.demand"
    );
    let full_total = full_guest
        .checked_mul(2)
        .expect("dual guest backing capacity overflow");
    let per_application = full_guest / applications;
    let app = app.unwrap_or(per_application);
    let total = total.unwrap_or(full_total);
    assert!(
        app <= per_application,
        "Application backing limit exceeds its arena"
    );
    assert!(
        total <= full_total,
        "total guest backing budget exceeds both arenas"
    );
    assert!(
        full_guest + app * applications <= total,
        "requested guest backing exceeds the total budget"
    );
    app
}

fn page_count(arguments: &[u8], key: &[u8]) -> Option<usize> {
    let mut matches = arguments
        .split(|byte| byte.is_ascii_whitespace())
        .filter_map(|argument| argument.strip_prefix(key));
    let bytes = matches.next()?;
    assert!(matches.next().is_none(), "duplicate guest backing limit");
    assert!(
        !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit),
        "invalid guest backing limit"
    );
    let value = core::str::from_utf8(bytes)
        .unwrap()
        .parse()
        .expect("guest backing limit overflow");
    assert!(value > 0, "guest backing limit must be positive");
    Some(value)
}

#[cfg(test)]
#[test]
fn retains_default_capacity_and_admits_exact_budget() {
    assert_eq!(app_backing_limit(b"", false, 65_536, 1), 65_536);
    assert_eq!(
        app_backing_limit(b"sill.demand.app-pages=104", true, 65_536, 1),
        104
    );
    assert_eq!(
        app_backing_limit(
            b"sill.demand.app-pages=104 sill.demand.total-pages=65640",
            true,
            65_536,
            1,
        ),
        104,
    );
}

#[cfg(test)]
#[test]
fn rejects_budget_below_the_sum_and_malformed_limits() {
    for arguments in [
        "sill.demand.app-pages=104 sill.demand.total-pages=65639",
        "sill.demand.total-pages=131071",
        "sill.demand.total-pages=131073",
        "sill.demand.app-pages=65537",
        "sill.demand.app-pages=0",
        "sill.demand.app-pages=",
        "sill.demand.app-pages=-1",
        "sill.demand.app-pages=+1",
        "sill.demand.app-pages=999999999999999999999999999",
        "sill.demand.app-pages=2 sill.demand.app-pages=3",
    ] {
        assert!(
            std::panic::catch_unwind(|| app_backing_limit(arguments.as_bytes(), true, 65_536, 1))
                .is_err()
        );
    }
    assert!(
        std::panic::catch_unwind(|| app_backing_limit(
            b"sill.demand.app-pages=104",
            false,
            65_536,
            1
        ))
        .is_err()
    );
}

#[cfg(test)]
#[test]
fn shared_admission_reserves_both_application_caps() {
    assert_eq!(app_backing_limit(b"", true, 65_536, 2), 32_768);
    for (total, admitted) in [(65_744, true), (65_743, false)] {
        let arguments = format!("sill.demand.app-pages=104 sill.demand.total-pages={total}");
        let result =
            std::panic::catch_unwind(|| app_backing_limit(arguments.as_bytes(), true, 65_536, 2));
        assert_eq!(result.ok(), admitted.then_some(104));
    }
}
