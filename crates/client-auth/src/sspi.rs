//! Windows SSPI üzerinden Negotiate. `unsafe` kod yalnızca burada ve `client-storage/src/dpapi.rs` içindedir.

use std::ffi::c_void;

use windows::Win32::Foundation::{SEC_E_OK, SEC_I_CONTINUE_NEEDED};
use windows::Win32::Security::Authentication::Identity::{
    AcquireCredentialsHandleW, DeleteSecurityContext, FreeContextBuffer, FreeCredentialsHandle,
    ISC_REQ_ALLOCATE_MEMORY, ISC_REQ_DELEGATE, ISC_REQ_FLAGS, ISC_REQ_MUTUAL_AUTH,
    InitializeSecurityContextW, SECBUFFER_TOKEN, SECBUFFER_VERSION, SECPKG_CRED_OUTBOUND,
    SECURITY_NATIVE_DREP, SecBuffer, SecBufferDesc,
};
use windows::Win32::Security::Credentials::SecHandle;
use windows::core::{HRESULT, HSTRING, w};

use crate::{AuthError, NegotiateContext, NegotiateTarget};

pub(crate) struct SspiContext {
    spn: String,
    flags: ISC_REQ_FLAGS,
    credentials: SecHandle,
    context: Option<SecHandle>,
}

impl SspiContext {
    pub(crate) fn new(target: &NegotiateTarget) -> Result<Self, AuthError> {
        let mut credentials = SecHandle::default();
        // SAFETY: Bütün işaretçiler çağrı boyunca yaşar; kimlik verisi verilmediği için
        // Windows mevcut oturumu kullanır.
        unsafe {
            AcquireCredentialsHandleW(
                None,
                w!("Negotiate"),
                SECPKG_CRED_OUTBOUND,
                None,
                None,
                None,
                None,
                &mut credentials,
                None,
            )
        }
        .map_err(|error| failed(&target.spn, error.code()))?;

        let mut flags = ISC_REQ_ALLOCATE_MEMORY | ISC_REQ_MUTUAL_AUTH;
        if target.delegate {
            flags |= ISC_REQ_DELEGATE;
        }
        Ok(Self {
            spn: target.spn.clone(),
            flags,
            credentials,
            context: None,
        })
    }
}

impl NegotiateContext for SspiContext {
    fn step(&mut self, server_token: Option<&[u8]>) -> Result<Vec<u8>, AuthError> {
        let spn = HSTRING::from(self.spn.as_str());
        // SSPI girdiyi değiştirmez ama değiştirilebilir işaretçi ister.
        let mut incoming = server_token.unwrap_or_default().to_vec();
        let mut input_buffer = SecBuffer {
            cbBuffer: incoming.len() as u32,
            BufferType: SECBUFFER_TOKEN,
            pvBuffer: incoming.as_mut_ptr().cast(),
        };
        let input = SecBufferDesc {
            ulVersion: SECBUFFER_VERSION,
            cBuffers: 1,
            pBuffers: &mut input_buffer,
        };
        let mut output_buffer = SecBuffer {
            BufferType: SECBUFFER_TOKEN,
            ..Default::default()
        };
        let mut output = SecBufferDesc {
            ulVersion: SECBUFFER_VERSION,
            cBuffers: 1,
            pBuffers: &mut output_buffer,
        };
        let mut attributes = 0u32;
        let mut next = self.context.unwrap_or_default();
        // SAFETY: Tamponlar ve tutamaçlar çağrı boyunca yaşar. İlk adımda bağlam ve
        // girdi yoktur; çıktı tamponunu SSPI ayırır, aşağıda biz bırakırız.
        let status = unsafe {
            InitializeSecurityContextW(
                Some(&self.credentials),
                self.context.as_ref().map(std::ptr::from_ref),
                Some(spn.as_ptr()),
                self.flags,
                0,
                SECURITY_NATIVE_DREP,
                server_token.is_some().then_some(std::ptr::from_ref(&input)),
                0,
                Some(&mut next),
                Some(&mut output),
                &mut attributes,
                None,
            )
        };
        let token = take_buffer(&output_buffer);
        if status != SEC_E_OK && status != SEC_I_CONTINUE_NEEDED {
            return Err(failed(&self.spn, status));
        }
        self.context = Some(next);
        Ok(token)
    }
}

impl Drop for SspiContext {
    fn drop(&mut self) {
        // SAFETY: Tutamaçlar SSPI'den alındı ve yalnızca burada bırakılır.
        unsafe {
            if let Some(context) = &self.context {
                let _ = DeleteSecurityContext(context);
            }
            let _ = FreeCredentialsHandle(&self.credentials);
        }
    }
}

/// SSPI'nin ayırdığı tamponu kopyalar ve bırakır.
fn take_buffer(buffer: &SecBuffer) -> Vec<u8> {
    if buffer.pvBuffer.is_null() {
        return Vec::new();
    }
    // SAFETY: SSPI `cbBuffer` baytlık geçerli bir alan döndürdü; kopyadan sonra kullanılmaz.
    unsafe {
        let bytes =
            std::slice::from_raw_parts(buffer.pvBuffer.cast::<u8>(), buffer.cbBuffer as usize)
                .to_vec();
        let _ = FreeContextBuffer(buffer.pvBuffer.cast::<c_void>());
        bytes
    }
}

fn failed(spn: &str, code: HRESULT) -> AuthError {
    let message = code.message();
    AuthError::Failed {
        spn: spn.into(),
        reason: format!("{} (0x{:08X})", message.trim(), code.0),
    }
}
