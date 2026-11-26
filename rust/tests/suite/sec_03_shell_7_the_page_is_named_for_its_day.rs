// §03-shell §7 / §09 §5: one exchange page per run, named `MMDD-HHMMSS-<first step>.html` in local time.

use naivepost::exchange_leg::page_stamp;
use naivepost::requests::format_started;

const NEWS_RUN: i64 = 1_795_268_576_000; // 2026-11-21 13:42:56 UTC

#[test]
fn s7_the_page_of_a_run_on_2026_11_21_is_named_1121() {
    assert_eq!(page_stamp(NEWS_RUN, 0), "1121-134256");
}

#[test]
fn s7_the_page_name_is_local_time_like_the_requests_row() {
    // An hour east of UTC: the same instant is 14:42:56 on both stamps.
    assert_eq!(page_stamp(NEWS_RUN, 3600), "1121-144256");
    assert_eq!(format_started(NEWS_RUN, 3600), "2026-11-21 14:42:56.000");
}

#[test]
fn s7_the_page_name_and_the_requests_row_agree_on_every_day() {
    let day_ms = 86_400_000i64;
    let start = 1_703_980_799_000i64; // 2023-12-30 23:59:59 UTC
    for n in 0..800 {
        let at = start + n * day_ms;
        let page = page_stamp(at, 0);
        let started = format_started(at, 0);
        let expected = format!(
            "{}{}-{}{}{}",
            &started[5..7],
            &started[8..10],
            &started[11..13],
            &started[14..16],
            &started[17..19]
        );
        assert_eq!(page, expected, "day {n}: {started}");
    }
    assert_eq!(
        page_stamp(1_709_251_199_000, 0),
        "0229-235959",
        "a leap day"
    );
    assert_eq!(
        page_stamp(951_868_800_000, 0),
        "0301-000000",
        "the day after 2000's leap day"
    );
    assert_eq!(
        page_stamp(1_798_758_000_000, 0),
        "1231-230000",
        "the last day of a year"
    );
}
