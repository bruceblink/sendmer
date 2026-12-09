use super::*;

#[test]
fn official_dictionary_is_complete_pinned_and_ordered() {
    let words = dictionary().unwrap();
    assert_eq!(words.len(), 7776);
    assert_eq!(words[0], "abacus");
    assert_eq!(words[7775], "zoom");
    assert_eq!(words.iter().filter(|w| w.contains('-')).count(), 4);
    assert_eq!(words[2008], "drop-down");
    assert_eq!(words[2527], "felt-tip");
    assert_eq!(words[6639], "t-shirt");
    assert_eq!(words[7747], "yo-yo");
    let profile = profile_bytes();
    assert_eq!(&profile[..5], &[0, 1, 0, 1, 6]);
    assert_eq!(&profile[5..], &WORDLIST_SHA256);
}

#[test]
fn rejection_sampling_is_exactly_uniform_over_all_u16_values() {
    let mut counts = vec![0u8; DICTIONARY_SIZE];
    for n in 0..ACCEPT_BELOW {
        let mut fill = |bytes: &mut [u8]| {
            bytes.copy_from_slice(&n.to_be_bytes());
            Ok(())
        };
        counts[draw_word(&mut fill).unwrap()] += 1;
    }
    assert!(counts.iter().all(|n| *n == 8));
    let mut samples = [ACCEPT_BELOW, u16::MAX, 7775, 7776].into_iter();
    let mut fill = |bytes: &mut [u8]| {
        bytes.copy_from_slice(&samples.next().unwrap().to_be_bytes());
        Ok(())
    };
    assert_eq!(draw_word(&mut fill).unwrap(), 7775);
    assert_eq!(draw_word(&mut fill).unwrap(), 0);
}

#[test]
fn fixed_generation_vector_and_repeated_words() {
    let mut samples = [0u16, 1, 2008, 2527, 6639, 7775].into_iter();
    let code = ShortCode::generate_with(|bytes| {
        bytes.copy_from_slice(&samples.next().unwrap().to_be_bytes());
        Ok(())
    })
    .unwrap();
    assert_eq!(
        code.expose(),
        "abacus abdomen drop-down felt-tip t-shirt zoom"
    );
    assert_eq!(
        ShortCode::parse(code.expose()).unwrap().expose(),
        code.expose()
    );
    let repeat = ShortCode::generate_with(|bytes| {
        bytes.fill(0);
        Ok(())
    })
    .unwrap();
    assert_eq!(repeat.expose(), "abacus abacus abacus abacus abacus abacus");
}

#[test]
fn canonical_roundtrip_and_ascii_normalization() {
    let canonical = "abacus abdomen drop-down felt-tip t-shirt yo-yo";
    for input in [
        canonical,
        "  ABACUS Abdomen DROP-DOWN  FELT-TIP T-SHIRT YO-YO  ",
        "abacus-abdomen-drop-down-felt-tip-t-shirt-yo-yo",
        "abacus-abdomen drop-down felt-tip-t-shirt yo-yo",
    ] {
        assert_eq!(ShortCode::parse(input).unwrap().expose(), canonical);
    }
    let code = ShortCode::generate().unwrap();
    assert_eq!(
        ShortCode::parse(code.expose()).unwrap().expose(),
        code.expose()
    );
}

#[test]
fn rejects_invalid_counts_words_delimiters_unicode_and_ambiguity() {
    for input in [
        "",
        "abacus abdomen",
        "abacus abdomen drop-down felt-tip t-shirt yo-yo zoom",
        "abacus abdomen drop-down felt-tip t-shirt notawordxyz",
        "abacus abdomen drop--down felt-tip t-shirt yo-yo",
        "-abacus abdomen drop-down felt-tip t-shirt yo-yo",
        "abacus abdomen drop-down felt-tip t-shirt yo-yo-",
        "abacus\tabdomen drop-down felt-tip t-shirt yo-yo",
        "abacus\nabdomen drop-down felt-tip t-shirt yo-yo",
        "abacus abdomen drop–down felt-tip t-shirt yo-yo",
        "ａｂａｃｕｓ abdomen drop-down felt-tip t-shirt yo-yo",
    ] {
        assert!(matches!(ShortCode::parse(input), Err(Error::Password)));
    }
    assert!(matches!(
        ShortCode::parse(&"a".repeat(257)),
        Err(Error::Password)
    ));
    // Synthetic dictionary makes two six-word segmentations possible:
    // exactly one of seven 'a' fragments can be grouped with its neighbor.
    assert!(matches!(
        normalize("a-a-a-a-a-a-a", &["a", "a-a"]),
        Err(Error::Password)
    ));
}

#[test]
fn entropy_failure_and_rejection_budget_never_return_partial_code() {
    let mut calls = 0;
    assert!(matches!(
        ShortCode::generate_with(|bytes| {
            calls += 1;
            bytes.fill(0);
            if calls == 3 {
                Err(Error::Random)
            } else {
                Ok(())
            }
        }),
        Err(Error::Random)
    ));
    assert_eq!(calls, 3);
    let mut calls = 0;
    assert!(matches!(
        ShortCode::generate_with(|bytes| {
            calls += 1;
            bytes.fill(0xff);
            Ok(())
        }),
        Err(Error::Random)
    ));
    assert_eq!(calls, MAX_DRAWS_PER_WORD);
}
