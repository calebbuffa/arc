use crate::TokenPlacement;
use crate::provider::{
    self, Authenticator, AuthorizationResponse, AuthorizationSession, Completion, Configuration,
    Credential, CredentialChain, CredentialProvider, HttpRequest, HttpResponse, InteractiveLogin,
    Kind, OAuthTokens, TokenStore, Transport,
};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

#[repr(C)]
pub struct CError {
    message: *const c_char,
    http_status: u16,
}

#[repr(C)]
pub struct CHeader {
    name: *const c_char,
    value: *const c_char,
}

#[repr(C)]
pub struct CRequest {
    url: *const c_char,
    body: *const c_char,
    headers: *const CHeader,
    header_count: usize,
}

type HttpCompletion = unsafe extern "C" fn(*mut c_void, c_int, u16, *const c_char, usize);
type Post = unsafe extern "C" fn(*mut c_void, *const CRequest, HttpCompletion, *mut c_void);
type Release = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CTransport {
    context: *mut c_void,
    post: Option<Post>,
    release: Option<Release>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CStore {
    context: *mut c_void,
    load: Option<unsafe extern "C" fn(*mut c_void, *mut *const c_char, *mut u16) -> c_int>,
    save: Option<unsafe extern "C" fn(*mut c_void, *const c_char, *mut u16) -> c_int>,
    release: Option<Release>,
}

type LoginCompletion =
    unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *const c_char, *const c_char);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CInteractiveLogin {
    context: *mut c_void,
    authorize: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
            LoginCompletion,
            *mut c_void,
        ),
    >,
    release: Option<Release>,
}

#[repr(C)]
pub struct CTokens {
    access_token: *const c_char,
    refresh_token: *const c_char,
    expires_at_ms: u64,
}

#[repr(C)]
pub struct CGrant {
    kind: c_int,
    client_id: *const c_char,
    client_secret: *const c_char,
    refresh_token: *const c_char,
    redirect_uri: *const c_char,
    code: *const c_char,
    code_verifier: *const c_char,
}

#[repr(C)]
pub struct CConfig {
    kind: c_int,
    placement: c_int,
    trusted_origins: *const *const c_char,
    trusted_origin_count: usize,
    issuer_origin: *const c_char,
    token_endpoint: *const c_char,
    client_id: *const c_char,
    client_secret: *const c_char,
    refresh_token: *const c_char,
    api_key: *const c_char,
    username: *const c_char,
    password: *const c_char,
    referer: *const c_char,
    server_url: *const c_char,
    portal: *const CAuthenticator,
    initial_token: *const CTokens,
}

pub struct CAuthenticator(Authenticator);
pub struct CCredentialProvider(Arc<dyn CredentialProvider>);
pub struct CDigest(crate::digest::DigestAuthenticator);
pub struct CCookieSession(crate::cookies::CookieSession);
pub struct CClientIdentity(crate::tls::ClientIdentity);
pub struct CIntegratedIdentity {
    identity: crate::integrated::Identity,
    username: Option<CString>,
    password: Option<CString>,
}

#[repr(C)]
pub struct CCredential {
    kind: c_int,
    value: *const c_char,
    password: *const c_char,
    placement: c_int,
}
pub struct CAuthorization {
    session: AuthorizationSession,
    url: CString,
    state: CString,
    verifier: CString,
}

type CredentialCompletion = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const CError);
type CredentialsCompletion =
    unsafe extern "C" fn(*mut c_void, *const CCredential, usize, *const CError);
type TokenCompletion = unsafe extern "C" fn(*mut c_void, *const CTokens, *const CError);

unsafe fn string(value: *const c_char) -> Result<String, provider::Error> {
    if value.is_null() {
        return Ok(String::new());
    }
    // SAFETY: The caller guarantees a readable NUL-terminated string.
    unsafe { CStr::from_ptr(value) }
        .to_str()
        .map(str::to_owned)
        .map_err(|_| provider::Error::new("input is not valid UTF-8"))
}

fn cstring(value: &str) -> CString {
    CString::new(value).expect("validated authentication string contains no NUL")
}

unsafe fn output_error(output: *mut CError, error: provider::Error) {
    if !output.is_null() {
        // SAFETY: The caller supplied a writable output parameter.
        unsafe {
            (*output).message = cstring(error.message).into_raw();
            (*output).http_status = error.http_status;
        }
    }
}

fn with_error(error: &provider::Error, callback: impl FnOnce(*const CError)) {
    let message = cstring(error.message);
    let error = CError {
        message: message.as_ptr(),
        http_status: error.http_status,
    };
    callback(&error);
}

struct ForeignTransport(CTransport);
// The C API requires the context and its callbacks to be thread-safe.
unsafe impl Send for ForeignTransport {}
unsafe impl Sync for ForeignTransport {}

impl Drop for ForeignTransport {
    fn drop(&mut self) {
        if let Some(release) = self.0.release {
            // SAFETY: The context is owned by this adapter until drop.
            unsafe { release(self.0.context) };
        }
    }
}

unsafe extern "C" fn http_complete(
    context: *mut c_void,
    success: c_int,
    status: u16,
    body: *const c_char,
    body_size: usize,
) {
    // SAFETY: post's exactly-once contract gives this callback exclusive ownership.
    let completion: Box<Completion<HttpResponse>> = unsafe { Box::from_raw(context.cast()) };
    let result = if success == 0 {
        Err(provider::Error::http(
            "authentication transport failed",
            status,
        ))
    } else {
        if body.is_null() && body_size != 0 {
            Err(provider::Error::new("authentication response body is null"))
        } else {
            // SAFETY: The caller guarantees the response body is valid during this call.
            let bytes = if body_size == 0 {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(body.cast::<u8>(), body_size) }
            };
            std::str::from_utf8(bytes)
                .map(|body| HttpResponse {
                    status,
                    body: body.to_owned(),
                })
                .map_err(|_| provider::Error::new("authentication response is not valid UTF-8"))
        }
    };
    completion(result);
}

impl Transport for ForeignTransport {
    fn post(&self, request: HttpRequest, completion: Completion<HttpResponse>) {
        let url = cstring(&request.url);
        let body = cstring(&request.body);
        let strings: Vec<_> = request
            .headers
            .iter()
            .map(|(n, v)| (cstring(n), cstring(v)))
            .collect();
        let headers: Vec<_> = strings
            .iter()
            .map(|(n, v)| CHeader {
                name: n.as_ptr(),
                value: v.as_ptr(),
            })
            .collect();
        let request = CRequest {
            url: url.as_ptr(),
            body: body.as_ptr(),
            headers: headers.as_ptr(),
            header_count: headers.len(),
        };
        let completion = Box::into_raw(Box::new(completion)).cast();
        // SAFETY: callback is validated at creation; request data lives through this call.
        unsafe {
            (self.0.post.expect("validated post callback"))(
                self.0.context,
                &request,
                http_complete,
                completion,
            )
        };
    }
}

struct ForeignInteractiveLogin(CInteractiveLogin);
unsafe impl Send for ForeignInteractiveLogin {}
unsafe impl Sync for ForeignInteractiveLogin {}

impl Drop for ForeignInteractiveLogin {
    fn drop(&mut self) {
        if let Some(release) = self.0.release {
            unsafe { release(self.0.context) };
        }
    }
}

unsafe extern "C" fn login_complete(
    context: *mut c_void,
    success: c_int,
    redirect_uri: *const c_char,
    state: *const c_char,
    code: *const c_char,
) {
    let completion: Box<Completion<AuthorizationResponse>> =
        unsafe { Box::from_raw(context.cast()) };
    let result = if success == 0 {
        Err(provider::Error::new("interactive login failed"))
    } else {
        unsafe {
            string(redirect_uri).and_then(|redirect_uri| {
                string(state).and_then(|state| {
                    string(code).map(|code| AuthorizationResponse {
                        redirect_uri,
                        state,
                        code,
                    })
                })
            })
        }
    };
    completion(result);
}

impl InteractiveLogin for ForeignInteractiveLogin {
    fn authorize(
        &self,
        authorize_url: &str,
        redirect_uri: &str,
        completion: Completion<AuthorizationResponse>,
    ) {
        let url = cstring(authorize_url);
        let redirect = cstring(redirect_uri);
        let completion = Box::into_raw(Box::new(completion)).cast();
        unsafe {
            (self.0.authorize.expect("validated login callback"))(
                self.0.context,
                url.as_ptr(),
                redirect.as_ptr(),
                login_complete,
                completion,
            );
        }
    }
}

struct ForeignStore(CStore);
// The C API requires the context and its callbacks to be thread-safe.
unsafe impl Send for ForeignStore {}
unsafe impl Sync for ForeignStore {}

impl Drop for ForeignStore {
    fn drop(&mut self) {
        if let Some(release) = self.0.release {
            // SAFETY: The context is owned by this adapter until drop.
            unsafe { release(self.0.context) };
        }
    }
}

impl TokenStore for ForeignStore {
    fn load(&self) -> Result<Option<String>, provider::Error> {
        let mut value = ptr::null();
        let mut status = 0;
        // SAFETY: The callback is validated and supplies a borrowed string.
        let success = unsafe {
            (self.0.load.expect("validated load callback"))(self.0.context, &mut value, &mut status)
        };
        if success == 0 {
            return Err(provider::Error::http(
                "refresh token storage failed",
                status,
            ));
        }
        if value.is_null() {
            Ok(None)
        } else {
            // SAFETY: The store guarantees the returned string remains valid.
            unsafe { string(value) }.map(Some)
        }
    }

    fn save(&self, refresh_token: &str) -> Result<(), provider::Error> {
        let value = cstring(refresh_token);
        let mut status = 0;
        // SAFETY: The callback is validated and value is borrowed during the call.
        let success = unsafe {
            (self.0.save.expect("validated save callback"))(
                self.0.context,
                value.as_ptr(),
                &mut status,
            )
        };
        if success == 0 {
            Err(provider::Error::http(
                "refresh token storage failed",
                status,
            ))
        } else {
            Ok(())
        }
    }
}

unsafe fn transport(
    value: *const CTransport,
) -> Result<Option<Arc<dyn Transport>>, provider::Error> {
    if value.is_null() {
        return Ok(None);
    }
    // SAFETY: The caller guarantees the structure is readable.
    let foreign = Arc::new(ForeignTransport(unsafe { *value }));
    if foreign.0.post.is_none() {
        return Err(provider::Error::new("HTTP transport callback is required"));
    }
    Ok(Some(foreign))
}

unsafe fn store(value: *const CStore) -> Result<Option<Arc<dyn TokenStore>>, provider::Error> {
    if value.is_null() {
        return Ok(None);
    }
    // SAFETY: The caller guarantees the structure is readable.
    let foreign = Arc::new(ForeignStore(unsafe { *value }));
    if foreign.0.load.is_none() || foreign.0.save.is_none() {
        return Err(provider::Error::new(
            "refresh token storage requires load and save callbacks",
        ));
    }
    Ok(Some(foreign))
}

unsafe fn configuration(
    config: &CConfig,
    store: Option<Arc<dyn TokenStore>>,
) -> Result<Configuration, provider::Error> {
    // SAFETY: Each string is either NULL or readable and NUL-terminated by the C API contract.
    unsafe {
        let kind = match config.kind {
            0 => Kind::Anonymous,
            1 => Kind::ApiKey(string(config.api_key)?),
            2 => Kind::ClientCredentials {
                client_id: string(config.client_id)?,
                client_secret: string(config.client_secret)?,
            },
            3 => Kind::RefreshToken {
                client_id: string(config.client_id)?,
                client_secret: if config.client_secret.is_null() {
                    None
                } else {
                    Some(string(config.client_secret)?)
                },
                refresh_token: string(config.refresh_token)?,
            },
            4 => Kind::PortalPassword {
                username: string(config.username)?,
                password: string(config.password)?,
                referer: string(config.referer)?,
            },
            5 => Kind::FederatedServer {
                server_url: string(config.server_url)?,
                portal: config
                    .portal
                    .as_ref()
                    .ok_or_else(|| provider::Error::new("portal authenticator is required"))?
                    .0
                    .clone(),
            },
            6 => Kind::Password {
                client_id: string(config.client_id)?,
                client_secret: if config.client_secret.is_null() {
                    None
                } else {
                    Some(string(config.client_secret)?)
                },
                username: string(config.username)?,
                password: string(config.password)?,
                scope: None,
            },
            7 => Kind::PortalDiscovery {
                referer: string(config.referer)?,
                expiration_minutes: Some(120),
            },
            8 => Kind::Interactive {
                client_id: string(config.client_id)?,
                client_secret: if config.client_secret.is_null() {
                    None
                } else {
                    Some(string(config.client_secret)?)
                },
            },
            _ => return Err(provider::Error::new("unsupported authentication kind")),
        };
        let placement = match config.placement {
            0 => TokenPlacement::Parameter,
            1 => TokenPlacement::Bearer,
            2 => TokenPlacement::EsriBearer,
            _ => return Err(provider::Error::new("unsupported token placement")),
        };
        if config.trusted_origin_count > 0 && config.trusted_origins.is_null() {
            return Err(provider::Error::new("trusted origin array is null"));
        }
        let origins = if config.trusted_origin_count == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(config.trusted_origins, config.trusted_origin_count)
        };
        let trusted_origins = origins
            .iter()
            .map(|&v| string(v))
            .collect::<Result<Vec<_>, _>>()?;
        let initial_token = if let Some(token) = config.initial_token.as_ref() {
            Some(OAuthTokens {
                access_token: string(token.access_token)?,
                refresh_token: if token.refresh_token.is_null() {
                    None
                } else {
                    Some(string(token.refresh_token)?)
                },
                expires_at: UNIX_EPOCH
                    .checked_add(Duration::from_millis(token.expires_at_ms))
                    .ok_or_else(|| provider::Error::new("token expiry is out of range"))?,
            })
        } else {
            None
        };
        Ok(Configuration {
            kind,
            placement,
            trusted_origins,
            issuer_origin: string(config.issuer_origin)?,
            token_endpoint: string(config.token_endpoint)?,
            initial_token,
            store,
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_create(
    config: *const CConfig,
    http: *const CTransport,
    storage: *const CStore,
    out: *mut *mut CAuthenticator,
    error: *mut CError,
) -> c_int {
    unsafe { create_with(config, http, storage, out, error, |_, _| Ok(())) }
}

unsafe fn create_with(
    config: *const CConfig,
    http: *const CTransport,
    storage: *const CStore,
    out: *mut *mut CAuthenticator,
    error: *mut CError,
    configure: impl FnOnce(&CConfig, &mut Configuration) -> Result<(), provider::Error>,
) -> c_int {
    // Take ownership of both contexts even when another input is invalid.
    let http = unsafe { transport(http) };
    let storage = unsafe { store(storage) };
    let result = (|| {
        let http = http?;
        let storage = storage?;
        let config = unsafe { config.as_ref() }
            .ok_or_else(|| provider::Error::new("configuration is required"))?;
        if out.is_null() {
            return Err(provider::Error::new("output is required"));
        }
        let mut parsed = unsafe { configuration(config, storage) }?;
        configure(config, &mut parsed)?;
        Authenticator::new(parsed, http)
    })();
    match result {
        Ok(auth) => {
            unsafe { *out = Box::into_raw(Box::new(CAuthenticator(auth))) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_create_generate_token(
    config: *const CConfig,
    binding: c_int,
    ip: *const c_char,
    expiration_minutes: u32,
    http: *const CTransport,
    out: *mut *mut CAuthenticator,
    error: *mut CError,
) -> c_int {
    unsafe {
        create_with(config, http, ptr::null(), out, error, |raw, parsed| {
            if raw.kind != 4 {
                return Err(provider::Error::new(
                    "generateToken requires portal password configuration",
                ));
            }
            let (referer, ip) = match binding {
                0 => (Some(string(raw.referer)?), None),
                1 => (None, Some(string(ip)?)),
                2 => (None, None),
                _ => return Err(provider::Error::new("unsupported generateToken binding")),
            };
            parsed.kind = Kind::GenerateToken(crate::protocol::GenerateTokenRequest {
                username: string(raw.username)?,
                password: string(raw.password)?,
                referer,
                ip,
                expiration_minutes: if expiration_minutes == 0 {
                    None
                } else {
                    Some(
                        u16::try_from(expiration_minutes)
                            .map_err(|_| provider::Error::new("expiration is out of range"))?,
                    )
                },
            });
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_create_oauth_password(
    config: *const CConfig,
    scope: *const c_char,
    http: *const CTransport,
    storage: *const CStore,
    out: *mut *mut CAuthenticator,
    error: *mut CError,
) -> c_int {
    unsafe {
        create_with(config, http, storage, out, error, |raw, parsed| {
            if raw.kind != 6 {
                return Err(provider::Error::new(
                    "OAuth password configuration is required",
                ));
            }
            if let Kind::Password {
                scope: configured, ..
            } = &mut parsed.kind
            {
                *configured = if scope.is_null() {
                    None
                } else {
                    Some(string(scope)?)
                };
            }
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authenticator_free(auth: *mut CAuthenticator) {
    if !auth.is_null() {
        drop(unsafe { Box::from_raw(auth) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_set_interactive_login(
    auth: *const CAuthenticator,
    authorize_endpoint: *const c_char,
    redirect_uri: *const c_char,
    login: *const CInteractiveLogin,
    error: *mut CError,
) -> c_int {
    let handler = unsafe { login.as_ref() }
        .copied()
        .map(ForeignInteractiveLogin);
    let result = (|| {
        let handler =
            handler.ok_or_else(|| provider::Error::new("interactive login is required"))?;
        if handler.0.authorize.is_none() {
            return Err(provider::Error::new(
                "interactive login callback is required",
            ));
        }
        let auth = unsafe { auth.as_ref() }
            .ok_or_else(|| provider::Error::new("authenticator is required"))?;
        auth.0.set_interactive_login(
            &unsafe { string(authorize_endpoint) }?,
            &unsafe { string(redirect_uri) }?,
            Arc::new(handler),
        )
    })();
    match result {
        Ok(()) => 1,
        Err(failure) => {
            unsafe { output_error(error, failure) };
            0
        }
    }
}

unsafe fn output_provider(
    result: Result<Arc<dyn CredentialProvider>, provider::Error>,
    out: *mut *mut CCredentialProvider,
    error: *mut CError,
) -> c_int {
    let result = if out.is_null() {
        Err(provider::Error::new("output is required"))
    } else {
        result
    };
    match result {
        Ok(provider) => {
            unsafe { *out = Box::into_raw(Box::new(CCredentialProvider(provider))) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_from_authenticator(
    auth: *const CAuthenticator,
    out: *mut *mut CCredentialProvider,
    error: *mut CError,
) -> c_int {
    let result = unsafe { auth.as_ref() }
        .ok_or_else(|| provider::Error::new("authenticator is required"))
        .map(|auth| Arc::new(auth.0.clone()) as Arc<dyn CredentialProvider>);
    unsafe { output_provider(result, out, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_basic(
    username: *const c_char,
    password: *const c_char,
    origins: *const *const c_char,
    count: usize,
    out: *mut *mut CCredentialProvider,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if (count > 0 && origins.is_null())
            || count > isize::MAX as usize / std::mem::size_of::<*const c_char>()
        {
            return Err(provider::Error::new("invalid trusted origin array"));
        }
        let origins = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(origins, count) }
        };
        let origins = origins
            .iter()
            .map(|value| unsafe { string(*value) })
            .collect::<Result<Vec<_>, _>>()?;
        let credentials = crate::BasicCredentials::new(unsafe { string(username) }?, unsafe {
            string(password)
        }?)
        .map_err(|error| provider::Error::new(error.0))?;
        Ok(
            Arc::new(provider::BasicProvider::new(credentials, &origins)?)
                as Arc<dyn CredentialProvider>,
        )
    })();
    unsafe { output_provider(result, out, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_chain(
    providers: *const *const CCredentialProvider,
    count: usize,
    out: *mut *mut CCredentialProvider,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if (count > 0 && providers.is_null())
            || count > isize::MAX as usize / std::mem::size_of::<*const CCredentialProvider>()
        {
            return Err(provider::Error::new("invalid provider array"));
        }
        let providers = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(providers, count) }
        };
        let providers = providers
            .iter()
            .map(|value| {
                unsafe { value.as_ref() }
                    .map(|provider| provider.0.clone())
                    .ok_or_else(|| provider::Error::new("credential provider is required"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Arc::new(CredentialChain::new(providers)) as Arc<dyn CredentialProvider>)
    })();
    unsafe { output_provider(result, out, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_free(provider: *mut CCredentialProvider) {
    if !provider.is_null() {
        drop(unsafe { Box::from_raw(provider) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_authenticate(
    provider: *const CCredentialProvider,
    target: *const c_char,
    completion: Option<CredentialsCompletion>,
    context: *mut c_void,
) {
    let Some(completion) = completion else { return };
    let result = unsafe { provider.as_ref() }
        .ok_or_else(|| provider::Error::new("credential provider is required"))
        .and_then(|provider| unsafe { string(target) }.map(|target| (provider.0.clone(), target)));
    match result {
        Err(error) => with_error(&error, |err| unsafe {
            completion(context, ptr::null(), 0, err)
        }),
        Ok((provider, target)) => {
            let context = context as usize;
            provider.authenticate_credentials(
                &target,
                Box::new(move |result| {
                    let context = context as *mut c_void;
                    match result {
                        Err(error) => with_error(&error, |err| unsafe {
                            completion(context, ptr::null(), 0, err)
                        }),
                        Ok(credentials) => {
                            let values = credentials
                                .iter()
                                .map(|credential| match credential {
                                    Credential::Token(token) => (
                                        1,
                                        cstring(token.value()),
                                        None,
                                        token.placement() as c_int,
                                    ),
                                    Credential::Basic(basic) => (
                                        2,
                                        cstring(basic.username()),
                                        Some(cstring(basic.password())),
                                        0,
                                    ),
                                })
                                .collect::<Vec<_>>();
                            let output = values
                                .iter()
                                .map(|(kind, value, password, placement)| CCredential {
                                    kind: *kind,
                                    value: value.as_ptr(),
                                    password: password
                                        .as_ref()
                                        .map_or(ptr::null(), |value| value.as_ptr()),
                                    placement: *placement,
                                })
                                .collect::<Vec<_>>();
                            unsafe {
                                completion(context, output.as_ptr(), output.len(), ptr::null())
                            };
                        }
                    }
                }),
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_provider_invalidate(
    provider: *const CCredentialProvider,
    rejected: *const c_char,
) {
    if let (Some(provider), Ok(rejected)) =
        (unsafe { provider.as_ref() }, unsafe { string(rejected) })
    {
        provider.0.invalidate_credential(&rejected);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_basic_authorization(
    username: *const c_char,
    password: *const c_char,
    out: *mut *mut c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null() {
            return Err(provider::Error::new("output is required"));
        }
        let basic = crate::BasicCredentials::new(unsafe { string(username) }?, unsafe {
            string(password)
        }?)
        .map_err(|error| provider::Error::new(error.0))?;
        provider::validate_basic(&basic)?;
        Ok(cstring(&basic.authorization_header()).into_raw())
    })();
    match result {
        Ok(header) => {
            unsafe { *out = header };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_string_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_cookie_session_create(
    origins: *const *const c_char,
    count: usize,
    out: *mut *mut CCookieSession,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null()
            || (count > 0 && origins.is_null())
            || count > isize::MAX as usize / std::mem::size_of::<*const c_char>()
        {
            return Err(provider::Error::new("invalid cookie session configuration"));
        }
        let origins = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(origins, count) }
        };
        let origins = origins
            .iter()
            .map(|value| unsafe { string(*value) })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(CCookieSession(crate::cookies::CookieSession::new(
            &origins,
        )?))
    })();
    match result {
        Ok(session) => {
            unsafe { *out = Box::into_raw(Box::new(session)) };
            1
        }
        Err(failure) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, failure) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_cookie_session_free(session: *mut CCookieSession) {
    if !session.is_null() {
        drop(unsafe { Box::from_raw(session) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_cookie_session_store(
    session: *const CCookieSession,
    target: *const c_char,
    value: *const c_char,
    error: *mut CError,
) -> c_int {
    let result = unsafe { session.as_ref() }
        .ok_or_else(|| provider::Error::new("cookie session is required"))
        .and_then(|session| {
            session
                .0
                .store(&unsafe { string(target) }?, &unsafe { string(value) }?)
        });
    match result {
        Ok(()) => 1,
        Err(failure) => {
            unsafe { output_error(error, failure) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_cookie_session_header(
    session: *const CCookieSession,
    target: *const c_char,
    out: *mut *mut c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null() {
            return Err(provider::Error::new("output is required"));
        }
        let session = unsafe { session.as_ref() }
            .ok_or_else(|| provider::Error::new("cookie session is required"))?;
        session.0.header(&unsafe { string(target) }?)
    })();
    match result {
        Ok(value) => {
            unsafe {
                *out = value
                    .map(|value| cstring(&value).into_raw())
                    .unwrap_or(ptr::null_mut())
            };
            1
        }
        Err(failure) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, failure) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_cookie_session_clear(session: *const CCookieSession) {
    if let Some(session) = unsafe { session.as_ref() } {
        session.0.clear();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_digest_create(
    username: *const c_char,
    password: *const c_char,
    origins: *const *const c_char,
    count: usize,
    out: *mut *mut CDigest,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null()
            || (count > 0 && origins.is_null())
            || count > isize::MAX as usize / std::mem::size_of::<*const c_char>()
        {
            return Err(provider::Error::new("invalid Digest configuration"));
        }
        let origins = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(origins, count) }
        };
        let origins = origins
            .iter()
            .map(|value| unsafe { string(*value) })
            .collect::<Result<Vec<_>, _>>()?;
        let credentials = crate::BasicCredentials::new(unsafe { string(username) }?, unsafe {
            string(password)
        }?)
        .map_err(|error| provider::Error::new(error.0))?;
        Ok(CDigest(crate::digest::DigestAuthenticator::new(
            credentials,
            &origins,
        )?))
    })();
    match result {
        Ok(digest) => {
            unsafe { *out = Box::into_raw(Box::new(digest)) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_integrated_identity_create(
    scheme: c_int,
    username: *const c_char,
    password: *const c_char,
    origins: *const *const c_char,
    count: usize,
    out: *mut *mut CIntegratedIdentity,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null()
            || username.is_null() != password.is_null()
            || count > isize::MAX as usize / std::mem::size_of::<*const c_char>()
            || (count > 0 && origins.is_null())
        {
            return Err(provider::Error::new("invalid integrated identity"));
        }
        let scheme = match scheme {
            0 => crate::integrated::Scheme::Ntlm,
            1 => crate::integrated::Scheme::Negotiate,
            _ => {
                return Err(provider::Error::new(
                    "unsupported integrated authentication scheme",
                ));
            }
        };
        let credentials = if username.is_null() {
            None
        } else {
            Some((unsafe { string(username) }?, unsafe { string(password) }?))
        };
        let origins = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(origins, count) }
        };
        let origins = origins
            .iter()
            .map(|value| unsafe { string(*value) })
            .collect::<Result<Vec<_>, _>>()?;
        let identity = crate::integrated::Identity::new(scheme, credentials, &origins)?;
        let (username, password) = match identity.credentials() {
            Some((username, password)) => (Some(cstring(username)), Some(cstring(password))),
            None => (None, None),
        };
        Ok(CIntegratedIdentity {
            identity,
            username,
            password,
        })
    })();
    match result {
        Ok(identity) => {
            unsafe { *out = Box::into_raw(Box::new(identity)) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_integrated_identity_free(identity: *mut CIntegratedIdentity) {
    if !identity.is_null() {
        drop(unsafe { Box::from_raw(identity) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_integrated_identity_info(
    identity: *const CIntegratedIdentity,
    scheme: *mut c_int,
    username: *mut *const c_char,
    password: *mut *const c_char,
) -> c_int {
    let Some(identity) = (unsafe { identity.as_ref() }) else {
        return 0;
    };
    if scheme.is_null() || username.is_null() || password.is_null() {
        return 0;
    }
    unsafe {
        *scheme = match identity.identity.scheme() {
            crate::integrated::Scheme::Ntlm => 0,
            crate::integrated::Scheme::Negotiate => 1,
        };
        *username = identity
            .username
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
        *password = identity
            .password
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_integrated_identity_validate_target(
    identity: *const CIntegratedIdentity,
    target: *const c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        let identity = unsafe { identity.as_ref() }
            .ok_or_else(|| provider::Error::new("integrated identity is required"))?;
        identity
            .identity
            .validate_target(&unsafe { string(target) }?)
    })();
    match result {
        Ok(()) => 1,
        Err(err) => {
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_client_identity_create(
    pem: *const u8,
    pem_size: usize,
    origins: *const *const c_char,
    count: usize,
    out: *mut *mut CClientIdentity,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null()
            || pem.is_null()
            || pem_size == 0
            || pem_size > isize::MAX as usize
            || count > isize::MAX as usize / std::mem::size_of::<*const c_char>()
            || (count > 0 && origins.is_null())
        {
            return Err(provider::Error::new("invalid client identity"));
        }
        let pem = unsafe { std::slice::from_raw_parts(pem, pem_size) }.to_vec();
        let origins = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(origins, count) }
        };
        let origins = origins
            .iter()
            .map(|value| unsafe { string(*value) })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(CClientIdentity(crate::tls::ClientIdentity::new(
            pem, &origins,
        )?))
    })();
    match result {
        Ok(identity) => {
            unsafe { *out = Box::into_raw(Box::new(identity)) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_client_identity_free(identity: *mut CClientIdentity) {
    if !identity.is_null() {
        drop(unsafe { Box::from_raw(identity) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_client_identity_pem(
    identity: *const CClientIdentity,
    pem: *mut *const u8,
    pem_size: *mut usize,
) -> c_int {
    if identity.is_null() || pem.is_null() || pem_size.is_null() {
        return 0;
    }
    let bytes = unsafe { &*identity }.0.pem();
    unsafe {
        *pem = bytes.as_ptr();
        *pem_size = bytes.len();
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_client_identity_validate_target(
    identity: *const CClientIdentity,
    target: *const c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        let identity = unsafe { identity.as_ref() }
            .ok_or_else(|| provider::Error::new("client identity is required"))?;
        identity.0.validate_target(&unsafe { string(target) }?)
    })();
    match result {
        Ok(()) => 1,
        Err(err) => {
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_digest_free(digest: *mut CDigest) {
    if !digest.is_null() {
        drop(unsafe { Box::from_raw(digest) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_digest_find_challenge(
    challenge: *const c_char,
    found: *mut c_int,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if found.is_null() {
            return Err(provider::Error::new("challenge result is required"));
        }
        let challenge = unsafe { string(challenge) }?;
        Ok(crate::digest::find_challenge(&challenge)?.is_some())
    })();
    match result {
        Ok(value) => {
            unsafe { *found = c_int::from(value) };
            1
        }
        Err(err) => {
            if !found.is_null() {
                unsafe { *found = 0 };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_digest_challenge(
    digest: *const CDigest,
    target: *const c_char,
    challenge: *const c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        let digest = unsafe { digest.as_ref() }
            .ok_or_else(|| provider::Error::new("Digest authenticator is required"))?;
        digest
            .0
            .challenge(&unsafe { string(target) }?, &unsafe { string(challenge) }?)
    })();
    match result {
        Ok(()) => 1,
        Err(err) => {
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_digest_authorization(
    digest: *const CDigest,
    method: *const c_char,
    target: *const c_char,
    body: *const u8,
    body_size: usize,
    body_available: c_int,
    out: *mut *mut c_char,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null()
            || body_size > isize::MAX as usize
            || (body_available != 0 && body_size > 0 && body.is_null())
        {
            return Err(provider::Error::new("invalid Digest request"));
        }
        let digest = unsafe { digest.as_ref() }
            .ok_or_else(|| provider::Error::new("Digest authenticator is required"))?;
        let body = if body_available == 0 {
            None
        } else if body_size == 0 {
            Some(&[][..])
        } else {
            Some(unsafe { std::slice::from_raw_parts(body, body_size) })
        };
        digest.0.authorization(
            &unsafe { string(method) }?,
            &unsafe { string(target) }?,
            body,
        )
    })();
    match result {
        Ok(value) => {
            unsafe {
                *out = value
                    .as_deref()
                    .map_or(ptr::null_mut(), |value| cstring(value).into_raw())
            };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authenticate(
    auth: *const CAuthenticator,
    target: *const c_char,
    completion: Option<CredentialCompletion>,
    context: *mut c_void,
) {
    let Some(completion) = completion else { return };
    let result = unsafe { auth.as_ref() }
        .ok_or_else(|| provider::Error::new("authenticator is required"))
        .and_then(|auth| unsafe { string(target) }.map(|target| (auth.0.clone(), target)));
    match result {
        Err(error) => with_error(&error, |err| unsafe {
            completion(context, ptr::null(), 0, err)
        }),
        Ok((auth, target)) => {
            let context = context as usize;
            auth.authenticate(
                &target,
                Box::new(move |result| {
                    let context = context as *mut c_void;
                    match result {
                        Ok(None) => unsafe { completion(context, ptr::null(), 0, ptr::null()) },
                        Ok(Some(token)) => {
                            let placement = match token.placement() {
                                TokenPlacement::Parameter => 0,
                                TokenPlacement::Bearer => 1,
                                TokenPlacement::EsriBearer => 2,
                            };
                            let token = cstring(token.value());
                            unsafe { completion(context, token.as_ptr(), placement, ptr::null()) };
                        }
                        Err(error) => with_error(&error, |err| unsafe {
                            completion(context, ptr::null(), 0, err)
                        }),
                    }
                }),
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_invalidate(auth: *const CAuthenticator, rejected: *const c_char) {
    if let Some(auth) = unsafe { auth.as_ref() }
        && let Ok(value) = unsafe { string(rejected) }
    {
        auth.0.invalidate(&value);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_error_clear(error: *mut CError) {
    if let Some(error) = unsafe { error.as_mut() } {
        if !error.message.is_null() {
            drop(unsafe { CString::from_raw(error.message.cast_mut()) });
            error.message = ptr::null();
        }
        error.http_status = 0;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_begin(
    authorize: *const c_char,
    token: *const c_char,
    client: *const c_char,
    redirect: *const c_char,
    out: *mut *mut CAuthorization,
    error: *mut CError,
) -> c_int {
    let result = (|| {
        if out.is_null() {
            return Err(provider::Error::new("output is required"));
        }
        let session = AuthorizationSession::new(
            &unsafe { string(authorize) }?,
            &unsafe { string(token) }?,
            &unsafe { string(client) }?,
            &unsafe { string(redirect) }?,
        )?;
        let url = CString::new(session.authorize_url.as_str())
            .map_err(|_| provider::Error::new("invalid authorization URL"))?;
        let state = cstring(session.state());
        let verifier = cstring(session.verifier());
        Ok(CAuthorization {
            session,
            url,
            state,
            verifier,
        })
    })();
    match result {
        Ok(session) => {
            unsafe { *out = Box::into_raw(Box::new(session)) };
            1
        }
        Err(err) => {
            if !out.is_null() {
                unsafe { *out = ptr::null_mut() };
            }
            unsafe { output_error(error, err) };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_url(
    session: *const CAuthorization,
) -> *const c_char {
    unsafe { session.as_ref() }.map_or(ptr::null(), |session| session.url.as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_state(
    session: *const CAuthorization,
) -> *const c_char {
    unsafe { session.as_ref() }.map_or(ptr::null(), |session| session.state.as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_verifier(
    session: *const CAuthorization,
) -> *const c_char {
    unsafe { session.as_ref() }.map_or(ptr::null(), |session| session.verifier.as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_free(session: *mut CAuthorization) {
    if !session.is_null() {
        drop(unsafe { Box::from_raw(session) });
    }
}

fn token_completion(completion: TokenCompletion, context: *mut c_void) -> Completion<OAuthTokens> {
    let context = context as usize;
    Box::new(move |result| {
        let context = context as *mut c_void;
        match result {
            Err(error) => with_error(&error, |error| unsafe {
                completion(context, ptr::null(), error)
            }),
            Ok(token) => {
                let access = cstring(&token.access_token);
                let refresh = token.refresh_token.as_deref().map(cstring);
                let millis = token
                    .expires_at
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|duration| u64::try_from(duration.as_millis()).ok());
                match millis {
                    None => with_error(
                        &provider::Error::new("token expiry is out of range"),
                        |error| unsafe { completion(context, ptr::null(), error) },
                    ),
                    Some(expires_at_ms) => {
                        let tokens = CTokens {
                            access_token: access.as_ptr(),
                            refresh_token: refresh
                                .as_ref()
                                .map_or(ptr::null(), |value| value.as_ptr()),
                            expires_at_ms,
                        };
                        unsafe { completion(context, &tokens, ptr::null()) };
                    }
                }
            }
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_authorization_exchange(
    session: *const CAuthorization,
    http: *const CTransport,
    state: *const c_char,
    code: *const c_char,
    completion: Option<TokenCompletion>,
    context: *mut c_void,
) {
    let transport = unsafe { transport(http) };
    let Some(completion) = completion else { return };
    let result = (|| {
        let transport = transport?
            .ok_or_else(|| provider::Error::new("an unauthenticated HTTP transport is required"))?;
        let session = unsafe { session.as_ref() }
            .ok_or_else(|| provider::Error::new("authorization session is required"))?;
        Ok((
            transport,
            session.session.clone(),
            unsafe { string(state) }?,
            unsafe { string(code) }?,
        ))
    })();
    match result {
        Err(error) => with_error(&error, |error| unsafe {
            completion(context, ptr::null(), error)
        }),
        Ok((transport, session, state, code)) => {
            session.exchange(
                &transport,
                &state,
                &code,
                token_completion(completion, context),
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcauth_oauth_exchange(
    http: *const CTransport,
    issuer: *const c_char,
    endpoint: *const c_char,
    grant: *const CGrant,
    completion: Option<TokenCompletion>,
    context: *mut c_void,
) {
    let transport = unsafe { transport(http) };
    let Some(completion) = completion else { return };
    let result = (|| {
        let transport = transport?
            .ok_or_else(|| provider::Error::new("an unauthenticated HTTP transport is required"))?;
        let grant = unsafe { grant.as_ref() }
            .ok_or_else(|| provider::Error::new("OAuth grant is required"))?;
        let client_id = unsafe { string(grant.client_id) }?;
        let client_secret = if grant.client_secret.is_null() {
            None
        } else {
            Some(unsafe { string(grant.client_secret) }?)
        };
        let grant = match grant.kind {
            0 => crate::protocol::OAuthGrant::ClientCredentials {
                client_id,
                client_secret: client_secret.unwrap_or_default(),
            },
            1 => crate::protocol::OAuthGrant::RefreshToken {
                client_id,
                client_secret,
                refresh_token: unsafe { string(grant.refresh_token) }?,
            },
            2 => crate::protocol::OAuthGrant::AuthorizationCode {
                client_id,
                client_secret,
                redirect_uri: unsafe { string(grant.redirect_uri) }?,
                code: unsafe { string(grant.code) }?,
                code_verifier: unsafe { string(grant.code_verifier) }?,
            },
            3 => crate::protocol::OAuthGrant::ExchangeRefreshToken {
                client_id,
                refresh_token: unsafe { string(grant.refresh_token) }?,
                redirect_uri: unsafe { string(grant.redirect_uri) }?,
            },
            _ => return Err(provider::Error::new("unsupported OAuth grant")),
        };
        Ok((
            transport,
            unsafe { string(issuer) }?,
            unsafe { string(endpoint) }?,
            grant,
        ))
    })();
    match result {
        Err(error) => with_error(&error, |error| unsafe {
            completion(context, ptr::null(), error)
        }),
        Ok((transport, issuer, endpoint, grant)) => provider::exchange_oauth(
            &transport,
            &issuer,
            &endpoint,
            &grant,
            token_completion(completion, context),
        ),
    }
}
