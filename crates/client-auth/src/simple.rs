use base64::{Engine, prelude::BASE64_STANDARD};
use client_core::request::{ApiKeyPlacement, Auth};

/// İsteğe eklenecek, tek adımlık kimlik bilgisi.
#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    Header { name: String, value: String },
    Query { name: String, value: String },
}

/// Basic, Bearer ve API key için kimlik bilgisini üretir. Kerberos ayrı yürür.
pub fn simple_credential(auth: &Auth) -> Option<Credential> {
    let authorization = |value| Credential::Header {
        name: "Authorization".into(),
        value,
    };
    match auth {
        Auth::None | Auth::Kerberos { .. } => None,
        Auth::Basic { username, password } => {
            let encoded = BASE64_STANDARD.encode(format!("{username}:{password}"));
            Some(authorization(format!("Basic {encoded}")))
        }
        Auth::Bearer { token } => Some(authorization(format!("Bearer {}", token.trim()))),
        Auth::ApiKey {
            name,
            value,
            placement,
        } => {
            let (name, value) = (name.trim().to_owned(), value.clone());
            Some(match placement {
                ApiKeyPlacement::Header => Credential::Header { name, value },
                ApiKeyPlacement::Query => Credential::Query { name, value },
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(auth: Auth) -> (String, String) {
        match simple_credential(&auth) {
            Some(Credential::Header { name, value }) => (name, value),
            _ => panic!("header bekleniyordu"),
        }
    }

    #[test]
    fn basic_uses_utf8() {
        let (name, value) = header(Auth::Basic {
            username: "çağrı".into(),
            password: "a:b".into(),
        });
        assert_eq!(name, "Authorization");
        assert_eq!(value, "Basic w6dhxJ9yxLE6YTpi");
    }

    #[test]
    fn bearer_ignores_pasted_whitespace() {
        let auth = Auth::Bearer {
            token: " abc\n".into(),
        };
        assert_eq!(header(auth).1, "Bearer abc");
    }

    #[test]
    fn api_key_goes_where_requested() {
        let key = |placement| Auth::ApiKey {
            name: "X-Key".into(),
            value: "1".into(),
            placement,
        };
        assert_eq!(header(key(ApiKeyPlacement::Header)).0, "X-Key");
        assert!(matches!(
            simple_credential(&key(ApiKeyPlacement::Query)),
            Some(Credential::Query { .. })
        ));
    }
}
