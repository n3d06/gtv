use super::*;

#[test]
fn deliver_retries_the_rest() {
    let mut got = Vec::new();
    let mut accept = [0, 2, 0, 3].into_iter();
    let sent = deliver(&[1, 2, 3, 4, 5], |rest| {
        let n = accept.next().unwrap();
        got.extend_from_slice(&rest[..n]);
        n
    });
    assert_eq!((sent, got), (5, vec![1, 2, 3, 4, 5]));

    let mut tries = 0;
    let sent = deliver(&[1, 2], |_| {
        tries += 1;
        0
    });
    assert_eq!((sent, tries), (0, SEND_TRIES));
}
