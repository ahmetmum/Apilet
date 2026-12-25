use base64::{Engine, prelude::BASE64_STANDARD};
use client_core::language::text;
use client_core::tr;

/// Kerberos'un kimin için ve nasıl yapılacağı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NegotiateTarget {
    pub spn: String,
    pub delegate: bool,
    /// TLS channel binding verisi için ayrılmış yer; henüz desteklenmiyor.
    pub channel_binding: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("{}", tr!(
        "Kerberos bileti alınamadı ve Windows NTLM'e düştü; NTLM desteklenmediği için istek \
         gönderilmedi. Bilgisayarın domain'e bağlı olduğunu ve SPN'i denetleyin: {spn}",
        "No Kerberos ticket could be obtained and Windows fell back to NTLM. NTLM is not \
         supported, so the request was not sent. Check that the computer is joined to the \
         domain and that the SPN is correct: {spn}"
    ))]
    NtlmFallback { spn: String },
    #[error(
        "{}",
        text(
            "Kerberos bu işletim sisteminde desteklenmiyor",
            "Kerberos is not supported on this operating system"
        )
    )]
    Unsupported,
    #[error(
        "{}",
        text(
            "Channel binding henüz desteklenmiyor",
            "Channel binding is not supported yet"
        )
    )]
    ChannelBinding,
    #[error("{}", tr!("Kerberos başarısız ({spn}): {reason}", "Kerberos failed ({spn}): {reason}"))]
    Failed { spn: String, reason: String },
}

/// Bir sunucuyla yürütülen Negotiate görüşmesi.
pub trait NegotiateContext: Send {
    /// Sunucunun token'ını işler (ilk adımda yoktur) ve gönderilecek token'ı üretir.
    ///
    /// Ağ üzerinden KDC'ye gidebilir, bu yüzden bloklar.
    fn step(&mut self, server_token: Option<&[u8]>) -> Result<Vec<u8>, AuthError>;
}

pub trait NegotiateProvider: Send + Sync {
    fn start(&self, target: &NegotiateTarget) -> Result<Box<dyn NegotiateContext>, AuthError>;
}

/// İşletim sisteminin mevcut oturumunu kullanır; parola istemez.
pub struct SystemNegotiate;

impl NegotiateProvider for SystemNegotiate {
    fn start(&self, target: &NegotiateTarget) -> Result<Box<dyn NegotiateContext>, AuthError> {
        if target.channel_binding.is_some() {
            return Err(AuthError::ChannelBinding);
        }
        #[cfg(windows)]
        return Ok(Box::new(crate::sspi::SspiContext::new(target)?));
        #[cfg(not(windows))]
        Err(AuthError::Unsupported)
    }
}

/// Token'ı denetleyip `Authorization` değerine çevirir. NTLM token'ı buradan geçemez.
pub fn authorization_value(token: &[u8], spn: &str) -> Result<String, AuthError> {
    const NTLM_SIGNATURE: &[u8] = b"NTLMSSP";
    if token
        .windows(NTLM_SIGNATURE.len())
        .any(|window| window == NTLM_SIGNATURE)
    {
        return Err(AuthError::NtlmFallback { spn: spn.into() });
    }
    Ok(format!("Negotiate {}", BASE64_STANDARD.encode(token)))
}

/// `WWW-Authenticate: Negotiate <token>` değerindeki token'ı çözer.
pub fn server_token(header: &str) -> Option<Vec<u8>> {
    let (scheme, token) = header.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("negotiate") {
        return None;
    }
    BASE64_STANDARD.decode(token.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> NegotiateTarget {
        NegotiateTarget {
            spn: "HTTP/apilet-yok.invalid".into(),
            delegate: false,
            channel_binding: None,
        }
    }

    #[test]
    fn ntlm_is_rejected_bare_and_wrapped() {
        for token in [&b"NTLMSSP\0\x01"[..], &b"\x60\x40\x06NTLMSSP\0"[..]] {
            assert!(matches!(
                authorization_value(token, "HTTP/a"),
                Err(AuthError::NtlmFallback { .. })
            ));
        }
    }

    #[test]
    fn other_tokens_round_trip() {
        let value = authorization_value(b"\x60\x01kerberos", "HTTP/a").unwrap();
        assert_eq!(server_token(&value).unwrap(), b"\x60\x01kerberos");
        assert_eq!(server_token("Negotiate"), None);
        assert_eq!(server_token("Basic YQ=="), None);
    }

    #[test]
    fn channel_binding_is_refused_until_supported() {
        let target = NegotiateTarget {
            channel_binding: Some(vec![1]),
            ..target()
        };
        assert!(matches!(
            SystemNegotiate.start(&target),
            Err(AuthError::ChannelBinding)
        ));
    }

    /// Var olmayan bir servis için Kerberos bileti çıkmaz: ya SSPI hata verir ya da
    /// NTLM üretir. İki durumda da gönderilebilir bir header oluşmamalıdır.
    #[cfg(windows)]
    #[test]
    fn unknown_service_never_yields_a_header() {
        let target = target();
        let header = SystemNegotiate
            .start(&target)
            .and_then(|mut context| context.step(None))
            .and_then(|token| authorization_value(&token, &target.spn));
        assert!(header.is_err());
    }
}
