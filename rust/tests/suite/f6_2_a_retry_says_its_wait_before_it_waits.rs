//! §09 §3: the retry ladder says each wait as it begins, not after the whole ladder, and a ⏹ that has landed says no
//! wait that will never happen. First rewrite: the lines reached the log after every rung, and a stop logged a retry.

use std::cell::RefCell;

use naivepost::llm_retry;

#[test]
fn f6_2_a_retry_says_its_wait_before_it_waits() {
    let events = RefCell::new(Vec::<String>::new());
    let mut tries = 0;
    let mut call = || -> Result<&str, String> {
        tries += 1;
        if tries < 2 {
            Err("503 busy".into())
        } else {
            Ok("answer")
        }
    };
    let made = llm_retry::run_saying(
        "cut",
        &mut call,
        &|_| {
            events.borrow_mut().push("slept".into());
            true
        },
        &|| false,
        &|_| false,
        &|line| events.borrow_mut().push(format!("said {line}")),
    );
    assert_eq!(made.answer, Some("answer"));
    let seen = events.borrow();
    assert!(
        seen[0].starts_with("said "),
        "the wait is said first: {seen:?}"
    );
    assert_eq!(seen[1], "slept", "{seen:?}");
}

#[test]
fn f6_2_a_stop_says_no_retry() {
    let mut call = || -> Result<(), String> { Err("503 busy".into()) };
    let made = llm_retry::run_saying("cut", &mut call, &|_| true, &|| true, &|_| false, &|_| {});
    assert!(made.stopped);
    assert!(
        made.logs.is_empty(),
        "no wait is said for a stopped run: {:?}",
        made.logs
    );
}
