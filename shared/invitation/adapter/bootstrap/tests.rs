use super::*;
use crate::invitation::{password_scalar, start_receiver};

const NOW: u64 = 1_790_000_000_000;
const PASSWORD: &[u8] = b"synthetic test words";

fn fixed_hex<const N: usize>(value: &str) -> [u8; N] {
    assert_eq!(value.len(), N * 2);
    std::array::from_fn(|index| u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).unwrap())
}

fn publish() -> PublishedOffer {
    PublishedOffer::new(NOW, 600_000, 53318).unwrap()
}

fn pin(offer: &PublishedOffer) -> PinnedOffer {
    PinnedOffer::parse(&offer.offer().encode(), &offer.offer().fingerprint(), NOW).unwrap()
}

#[test]
fn generated_offer_binds_fresh_attempt_and_real_pake() {
    let publisher = publish();
    let offer = publisher.offer();
    let encoded = offer.encode();
    assert_eq!(encoded.len(), OFFER_BYTES);
    assert_eq!(Offer::parse(&encoded), Ok(offer.clone()));
    let receiver = pin(&publisher).begin(NOW).unwrap();
    let sender = publisher.bind_attempt(&receiver.hello(), NOW).unwrap();
    assert_eq!(receiver.context().bytes(), sender.context().bytes());
    assert_eq!(sender.context().envelope_digest, offer.digest());
    let another = pin(&publisher).begin(NOW).unwrap();
    assert_ne!(another.context().attempt_id, receiver.context().attempt_id);
    assert_ne!(
        another.context().receiver_id,
        receiver.context().receiver_id
    );
    assert_ne!(publish().offer().invitation_id(), offer.invitation_id());

    let sender_code = ShortCode::generate().unwrap();
    let upper = zeroize::Zeroizing::new(sender_code.expose().to_ascii_uppercase());
    let receiver_code = ShortCode::parse(&upper).unwrap();
    let (pa, a) = receiver.start_pake(&receiver_code).unwrap();
    let sig_a = receiver.sign_share(&pa).unwrap();
    sender.verify_receiver_share(&pa, &sig_a).unwrap();
    let (pb, b) = sender.start_pake(&sender_code).unwrap();
    let sig_b = sender.sign_share(&pa, &pb).unwrap();
    receiver.verify_sender_share(&pa, &pb, &sig_b).unwrap();
    assert_eq!(
        another.verify_sender_share(&pa, &pb, &sig_b),
        Err(Error::Identity)
    );
    let a = a.finish(&pb).unwrap();
    let b = b.finish(&pa).unwrap();
    let ca = a.confirmation().to_vec();
    let cb = b.confirmation().to_vec();
    let sender = b.confirm(&ca).unwrap();
    let receiver = a.confirm(&cb).unwrap();
    assert_eq!(
        &*receiver
            .open(sender.seal(b"synthetic-ticket").unwrap())
            .unwrap(),
        b"synthetic-ticket"
    );
}

#[test]
fn strict_offer_lengths_profile_uuid_key_and_pin() {
    let publisher = publish();
    let offer = publisher.offer();
    assert_eq!(offer.profile, BootstrapProfile::Legacy);
    let encoded = offer.encode();
    let profile_start = OFFER_DOMAIN.len();
    assert_eq!(&encoded[profile_start..profile_start + 5], &[0, 2, 0, 1, 1]);
    let expected = publisher.offer().fingerprint();
    for length in 0..encoded.len() {
        assert!(matches!(
            Offer::parse(&encoded[..length]),
            Err(Error::Offer)
        ));
    }
    let mut extra = encoded.clone();
    extra.push(0);
    assert!(matches!(Offer::parse(&extra), Err(Error::Offer)));
    for offset in [
        0,
        OFFER_DOMAIN.len(),
        OFFER_DOMAIN.len() + 4,
        OFFER_DOMAIN.len() + 5 + 6,
        OFFER_DOMAIN.len() + 5 + 8,
    ] {
        let mut bad = encoded.clone();
        bad[offset] = 0;
        if bad[offset] == encoded[offset] {
            bad[offset] = 0xff;
        }
        assert!(Offer::parse(&bad).is_err());
    }
    let mut weak = encoded.clone();
    weak[OFFER_DOMAIN.len() + 29..OFFER_DOMAIN.len() + 61].fill(0);
    assert!(matches!(Offer::parse(&weak), Err(Error::Identity)));
    let mut zero_port = encoded.clone();
    zero_port[OFFER_DOMAIN.len() + 61..OFFER_DOMAIN.len() + 63].fill(0);
    assert!(matches!(Offer::parse(&zero_port), Err(Error::Offer)));
    assert!(matches!(
        PinnedOffer::parse(&encoded, &[0; 32], NOW),
        Err(Error::Identity)
    ));
    assert!(matches!(
        PinnedOffer::parse(&encoded, &expected, publisher.offer().expires_at_ms()),
        Err(Error::Expired)
    ));
}

#[test]
fn changed_offer_or_attempt_cannot_bind_to_original_signature() {
    let publisher = publish();
    let encoded = publisher.offer().encode();
    // The fingerprint only pins the identity. A modified endpoint/expiry
    // must still fail the sender's original offer digest check.
    let mut changed = encoded;
    changed[OFFER_DOMAIN.len() + 62] ^= 1;
    let receiver = PinnedOffer::parse(&changed, &publisher.offer().fingerprint(), NOW)
        .unwrap()
        .begin(NOW)
        .unwrap();
    assert!(matches!(
        publisher.bind_attempt(&receiver.hello(), NOW),
        Err(Error::Offer)
    ));

    let receiver = pin(&publisher).begin(NOW).unwrap();
    let mut hello = receiver.hello();
    assert!(matches!(
        publisher.bind_attempt(&hello[..HELLO_BYTES - 1], NOW),
        Err(Error::Offer)
    ));
    hello[0] ^= 1;
    let wrong = publisher.bind_attempt(&hello, NOW).unwrap();
    let w = password_scalar(PASSWORD, receiver.context()).unwrap();
    let (pa, _) = start_receiver(receiver.context(), &w).unwrap();
    let signature = receiver.sign_share(&pa).unwrap();
    assert_eq!(
        wrong.verify_receiver_share(&pa, &signature),
        Err(Error::Identity)
    );
    hello = receiver.hello();
    hello[16..48].fill(0);
    assert!(matches!(
        publisher.bind_attempt(&hello, NOW),
        Err(Error::Identity)
    ));
    assert!(matches!(
        publisher.bind_attempt(&receiver.hello(), publisher.offer().expires_at_ms()),
        Err(Error::Expired)
    ));
}

#[test]
fn entropy_errors_and_invalid_ttl_fail_without_bootstrap() {
    let fail = |bytes: &mut [u8]| {
        bytes[0] = 0x42;
        Err(Error::Random)
    };
    assert!(matches!(
        PublishedOffer::new_with(NOW, 600_000, 53318, fail),
        Err(Error::Random)
    ));
    assert!(matches!(
        pin(&publish()).begin_with(NOW, fail),
        Err(Error::Random)
    ));
    for ttl in [0, MAX_TTL_MS + 1] {
        assert!(matches!(
            PublishedOffer::new(NOW, ttl, 53318),
            Err(Error::Offer)
        ));
    }
    assert!(matches!(
        PublishedOffer::new(u64::MAX, 1, 53318),
        Err(Error::Offer)
    ));
    assert!(matches!(PublishedOffer::new(NOW, 1, 0), Err(Error::Offer)));
    let publisher = publish();
    assert!(matches!(
        pin(&publisher).begin(publisher.offer().expires_at_ms()),
        Err(Error::Expired)
    ));
}

#[test]
fn canonical_offer_and_original_fingerprint_fixed_vectors() {
    let old = [
        115, 101, 110, 100, 109, 101, 114, 47, 105, 110, 118, 105, 116, 97, 116, 105, 111, 110, 45,
        111, 102, 102, 101, 114, 47, 118, 49, 0, 0, 1, 0, 1, 1, 184, 166, 226, 212, 63, 107, 77,
        132, 183, 216, 44, 123, 159, 90, 30, 48, 0, 0, 1, 160, 196, 80, 108, 0, 215, 90, 152, 1,
        130, 177, 10, 183, 213, 75, 254, 211, 201, 100, 7, 58, 14, 225, 114, 243, 218, 166, 35, 37,
        175, 2, 26, 104, 247, 7, 81, 26, 208, 70,
    ];
    assert!(matches!(Offer::parse(&old), Err(Error::Offer)));
    let bytes = [
        115, 101, 110, 100, 109, 101, 114, 47, 105, 110, 118, 105, 116, 97, 116, 105, 111, 110, 45,
        111, 102, 102, 101, 114, 47, 118, 49, 0, 0, 2, 0, 1, 1, 184, 166, 226, 212, 63, 107, 77,
        132, 183, 216, 44, 123, 159, 90, 30, 48, 0, 0, 1, 160, 196, 80, 108, 0, 215, 90, 152, 1,
        130, 177, 10, 183, 213, 75, 254, 211, 201, 100, 7, 58, 14, 225, 114, 243, 218, 166, 35, 37,
        175, 2, 26, 104, 247, 7, 81, 26, 208, 70, 0, 1, 0, 1, 6, 173, 221, 53, 83, 101, 17, 89,
        122, 2, 250, 10, 159, 241, 229, 40, 70, 119, 184, 136, 59, 131, 233, 134, 228, 63, 21, 163,
        219, 153, 107, 144, 62,
    ];
    let offer = Offer::parse(&bytes).unwrap();
    assert_eq!(offer.profile, BootstrapProfile::Legacy);
    assert_eq!(offer.encode(), bytes);
    assert_eq!(
        offer.digest(),
        [
            162, 137, 153, 149, 15, 52, 231, 20, 108, 37, 223, 79, 102, 194, 46, 144, 131, 201,
            216, 191, 102, 185, 105, 41, 62, 181, 184, 240, 188, 15, 125, 21
        ]
    );
    for offset in (OFFER_BYTES - 37)..OFFER_BYTES {
        let mut modified = bytes;
        modified[offset] ^= 1;
        assert!(matches!(Offer::parse(&modified), Err(Error::Offer)));
    }
    // Original repository fingerprint vector, independent of key validation.
    assert_eq!(
        fingerprint(
            &[
                184, 166, 226, 212, 63, 107, 77, 132, 183, 216, 44, 123, 159, 90, 30, 48
            ],
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23, 24, 25, 26, 27, 28, 29, 30, 31
            ]
        ),
        [
            39, 240, 15, 151, 177, 212, 195, 105, 199, 214, 147, 219, 187, 243, 19, 103, 232, 19,
            13, 215, 224, 132, 240, 39, 226, 64, 11, 122, 222, 144, 93, 205
        ]
    );
}

#[test]
fn production_profile_offer_and_context_match_independent_vectors() {
    let expires_at_ms = 0x0102_0304_0506_0708;
    let sender_now_ms = expires_at_ms - 8;
    let (offer, receiver_context) = production_context_vector();
    let expected_sender_id =
        fixed_hex::<32>("a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0");
    let expected_offer = fixed_hex::<128>(concat!(
        "73656e646d65722f696e7669746174696f6e2d6f666665722f763100",
        "0004000101000102030405460788090a0b0c0d0e0f",
        "0102030405060708",
        "a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0",
        "d02e",
        "0001000106addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e"
    ));
    let expected_offer_digest =
        fixed_hex::<32>("4300e31133a78c80ae625d685a9c6cc20239bb673bc4b9b7f6c394971af5ba9d");
    let expected_fingerprint =
        fixed_hex::<32>("fde725a1ca7deaf918edab2db0f1f9b26f017687f877e7daf13908dc68eb783c");

    assert_eq!(offer.sender_id, expected_sender_id);
    assert_eq!(offer.profile(), BootstrapProfile::DirectoryV1);
    assert_eq!(offer.encode(), expected_offer);
    assert_eq!(offer.digest(), expected_offer_digest);
    assert_eq!(offer.fingerprint(), expected_fingerprint);
    let parsed = Offer::parse_profile(BootstrapProfile::DirectoryV1, &expected_offer).unwrap();
    assert_eq!(&parsed, &offer);
    let parsed_pinned = Offer::parse_pinned(
        BootstrapProfile::DirectoryV1,
        &expected_offer,
        &expected_fingerprint,
        sender_now_ms,
    )
    .unwrap();
    assert_eq!(&parsed_pinned, &offer);
    assert_eq!(parsed_pinned.profile(), BootstrapProfile::DirectoryV1);

    let mut legacy_offer = offer;
    legacy_offer.profile = BootstrapProfile::Legacy;
    assert_eq!(legacy_offer.fingerprint(), expected_fingerprint);
    assert!(Offer::parse(&expected_offer).is_err());
    assert!(Offer::parse_profile(BootstrapProfile::RecoveryV1, &expected_offer).is_err());
    assert!(Offer::parse_profile(BootstrapProfile::DirectoryV1, &legacy_offer.encode()).is_err());
    assert!(Offer::parse_profile(BootstrapProfile::DirectoryV1, &expected_offer[..127]).is_err());
    assert!(matches!(
        Offer::parse_pinned(
            BootstrapProfile::DirectoryV1,
            &expected_offer,
            &[0; 32],
            sender_now_ms,
        ),
        Err(Error::Identity)
    ));
    assert!(matches!(
        Offer::parse_pinned(
            BootstrapProfile::DirectoryV1,
            &expected_offer,
            &expected_fingerprint,
            expires_at_ms,
        ),
        Err(Error::Expired)
    ));

    let expected_context = fixed_hex::<171>(concat!(
        "73656e646d65722f696e7669746174696f6e2d636f6e746578742f763100",
        "0001000101",
        "000102030405460788090a0b0c0d0e0f",
        "101112131415461798191a1b1c1d1e1f",
        "0102030405060708",
        "d04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c9778737",
        "a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0",
        "4300e31133a78c80ae625d685a9c6cc20239bb673bc4b9b7f6c394971af5ba9d"
    ));
    let expected_context_digest =
        fixed_hex::<32>("72f5b693973c79869703c6209a3b31843f9163c43702523ac29fe3386727f556");
    assert_eq!(receiver_context.bytes(), expected_context);
    assert_eq!(receiver_context.envelope_digest, expected_offer_digest);
    assert_eq!(sha256(&receiver_context.bytes()), expected_context_digest);
}
