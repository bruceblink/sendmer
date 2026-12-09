//! All public entry points use fallible OS entropy. The private injection
//! seam exists solely for checking failure before emitting any material.
use crate::invitation::Error;
use chacha20::ChaCha20Rng;
use rand_core::SeedableRng;
use zeroize::Zeroizing;

pub fn os_fill(out: &mut [u8]) -> Result<(), Error> {
    getrandom::fill(out).map_err(|_| Error::Random)
}

pub fn random<const N: usize>(
    fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
) -> Result<Zeroizing<[u8; N]>, Error> {
    let mut bytes = Zeroizing::new([0; N]);
    fill(&mut *bytes)?;
    Ok(bytes)
}

// The SPAKE2 library requires an infallible CryptoRng. Obtain a fresh
// fallible system seed first and use an existing ChaCha20 CSPRNG. No
// UnwrapErr or public deterministic/test scalar constructor.
pub fn rng(fill: impl FnOnce(&mut [u8]) -> Result<(), Error>) -> Result<ChaCha20Rng, Error> {
    let seed = random::<32>(fill)?;
    Ok(ChaCha20Rng::from_seed(*seed))
}
