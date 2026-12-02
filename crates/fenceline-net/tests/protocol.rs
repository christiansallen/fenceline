use fenceline_net::{CodeError, FrameError, RoomCode, ToHost, decode, encode};

#[test]
fn code_parse_roundtrip_and_rejects_ambiguous() {
    let code = RoomCode::parse("abc-234").unwrap();
    assert_eq!(code.to_string(), "ABC234");
    assert_eq!(RoomCode::parse(" ab c2 34 ").unwrap(), code);
    assert_eq!(
        RoomCode::parse("ABC1O0"),
        Err(CodeError::InvalidCharacter('1'))
    );
    assert_eq!(
        RoomCode::parse("ABC"),
        Err(CodeError::WrongLength { found: 3 })
    );
}

#[test]
fn generated_codes_parse_and_differ() {
    let mut rng = fenceline_core::rng::Rng::new(9);
    let a = RoomCode::generate(&mut rng);
    let b = RoomCode::generate(&mut rng);
    assert_ne!(a, b);
    assert_eq!(RoomCode::parse(&a.to_string()), Ok(a));
}

#[test]
fn join_proof_binds_both_endpoints() {
    let code = RoomCode::parse("ABC234").unwrap();
    let proof = code.join_proof(&[1; 32], &[2; 32]);
    assert_ne!(proof, code.join_proof(&[1; 32], &[3; 32]));
    assert_ne!(
        proof,
        RoomCode::parse("ABC235")
            .unwrap()
            .join_proof(&[1; 32], &[2; 32])
    );
}

#[test]
fn frames_roundtrip_and_reject_wrong_version_and_oversize() {
    let frame = encode(&ToHost::Leave).unwrap();
    assert_eq!(decode::<ToHost>(&frame), Ok(ToHost::Leave));
    let mut wrong = frame.clone();
    wrong[0] = 99;
    assert_eq!(
        decode::<ToHost>(&wrong),
        Err(FrameError::VersionMismatch { theirs: 99 })
    );
    assert_eq!(decode::<ToHost>(&[]), Err(FrameError::Empty));
    let huge = vec![1_u8; 70 * 1024];
    assert!(matches!(
        decode::<ToHost>(&huge),
        Err(FrameError::TooLarge { .. })
    ));
}

#[test]
fn off_board_position_does_not_decode() {
    use fenceline_core::board::Pos;
    use fenceline_core::game::Action;
    let frame = encode(&ToHost::Act(Action::Place(Pos { row: 7, col: 0 }))).unwrap();
    assert!(decode::<ToHost>(&frame).is_err());
    let ok = encode(&ToHost::Act(Action::Place(Pos { row: 6, col: 6 }))).unwrap();
    assert!(decode::<ToHost>(&ok).is_ok());
}
