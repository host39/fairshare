use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree};
use aws_lc_rs::error::Unspecified;
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Prk, Salt};
use aws_lc_rs::rand;

/// The largest message push services must take, and the record size it is announced with.
const MAX_BODY: usize = 4096;
const HEADER: usize = 86;
const TAG: usize = 16;
/// Messages are padded to a multiple of this, which hides their exact length.
const BUCKET: usize = 256;

/// Encrypts `payload` for one device (RFC 8291, with the `aes128gcm` coding of RFC 8188). `None`
/// when it does not fit in a message.
pub(crate) fn encrypt(
    payload: &[u8],
    device_key: &[u8],
    secret: &[u8],
) -> Result<Option<Vec<u8>>, Unspecified> {
    let bare = HEADER + payload.len() + 1 + TAG;
    if bare > MAX_BODY {
        return Ok(None);
    }
    let padding = bare.next_multiple_of(BUCKET) - bare;
    let mut salt = [0; 16];
    rand::fill(&mut salt)?;
    let own = PrivateKey::generate(&ECDH_P256)?;
    seal(payload, padding, device_key, secret, salt, &own).map(Some)
}

fn seal(
    payload: &[u8],
    padding: usize,
    device_key: &[u8],
    secret: &[u8],
    salt: [u8; 16],
    own: &PrivateKey,
) -> Result<Vec<u8>, Unspecified> {
    let own_key = own.compute_public_key()?;
    let peer = UnparsedPublicKey::new(&ECDH_P256, device_key);
    let shared = agree(own, peer, Unspecified, |shared| {
        Ok(Salt::new(HKDF_SHA256, secret).extract(shared))
    })?;
    let input: [u8; 32] = derive(&shared, &[b"WebPush: info\0", device_key, own_key.as_ref()])?;
    let keys = Salt::new(HKDF_SHA256, &salt).extract(&input);
    let key: [u8; 16] = derive(&keys, &[b"Content-Encoding: aes128gcm\0"])?;
    let nonce: [u8; 12] = derive(&keys, &[b"Content-Encoding: nonce\0"])?;

    // The only, so the last, record: the payload, a delimiter, then padding.
    let mut record = payload.to_vec();
    record.push(2);
    record.resize(record.len() + padding, 0);
    LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key)?).seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::empty(),
        &mut record,
    )?;

    let mut body = Vec::with_capacity(HEADER + record.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&[0, 0, 0x10, 0]);
    body.push(65);
    body.extend_from_slice(own_key.as_ref());
    body.append(&mut record);
    Ok(body)
}

struct Length<const N: usize>;

impl<const N: usize> KeyType for Length<N> {
    fn len(&self) -> usize {
        N
    }
}

fn derive<const N: usize>(key: &Prk, info: &[&[u8]]) -> Result<[u8; N], Unspecified> {
    let mut output = [0; N];
    key.expand(info, Length::<N>)?.fill(&mut output)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
    use fairshare_core::BoxError;
    use fairshare_core::domains::push::MAX_PAYLOAD;

    use super::*;

    const DEVICE: &str =
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";

    /// The example of RFC 8291, appendix A.
    #[test]
    fn matches_the_standard() -> Result<(), BoxError> {
        let own = BASE64.decode("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")?;
        let salt = BASE64.decode("DGv6ra1nlYgDCS1FRnbzlw")?;
        let body = seal(
            b"When I grow up, I want to be a watermelon",
            0,
            &BASE64.decode(DEVICE)?,
            &BASE64.decode(SECRET)?,
            salt.as_slice().try_into()?,
            &PrivateKey::from_private_key(&ECDH_P256, &own)?,
        )?;
        assert_eq!(
            BASE64.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocI\
             nmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWG\
             NWQexSgSxsj_Qulcy4a-fN"
        );
        Ok(())
    }

    #[test]
    fn pads_to_buckets_up_to_the_limit() -> Result<(), BoxError> {
        let (key, secret) = (BASE64.decode(DEVICE)?, BASE64.decode(SECRET)?);
        let size = |length: usize| {
            encrypt(&vec![b'x'; length], &key, &secret).map(|body| body.map(|body| body.len()))
        };
        assert_eq!(size(0)?, Some(256));
        assert_eq!(size(153)?, Some(256));
        assert_eq!(size(154)?, Some(512));
        assert_eq!(size(MAX_PAYLOAD)?, Some(MAX_BODY));
        assert_eq!(size(MAX_PAYLOAD + 1)?, None);
        assert!(encrypt(b"x", &[4; 65], &secret).is_err());
        Ok(())
    }
}
