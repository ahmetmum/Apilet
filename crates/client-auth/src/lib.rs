//! Kimlik doğrulama: Basic, Bearer, API key ve Kerberos.

mod negotiate;
mod simple;
#[cfg(windows)]
mod sspi;

pub use negotiate::{
    AuthError, NegotiateContext, NegotiateProvider, NegotiateTarget, SystemNegotiate,
    authorization_value, server_token,
};
pub use simple::{Credential, simple_credential};
