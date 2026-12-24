use super::*;

#[test]
fn file_round_trip() {
    for (method, name) in NAMES[..CUSTOM].iter().enumerate() {
        let keys = keys(method);
        assert!(parse(&write(&keys)) == keys, "{name}");
    }
}

#[test]
fn odd_keys_and_lines() {
    let keys = parse("DAU_SAC = =\r\nDAU_HUYEN = #\nDAU_HOI = Q\nLA = x\nDAU_NGA = ab\nDAU_NANG =\n");
    let want = [('#', Act::Tone(2)), ('=', Act::Tone(1)), ('q', Act::Tone(3))];
    assert_eq!(keys.list().collect::<Vec<_>>(), want);
}

#[test]
fn empty_file_is_telex() {
    assert!(parse("# trống\n") == TELEX);
}
