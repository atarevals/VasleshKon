//! The TLS client behind probes, DNS over HTTPS and the update bridge.
//! Windows decides which certificates to trust, so company and user roots count.

use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::net::{SocketAddrV4, TcpStream};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::Resumption;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    WebPkiSupportedAlgorithms, ring, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::version::{TLS12, TLS13};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error,
    SignatureScheme, StreamOwned,
};
use vk_core::hello::{parse_sni, plan};
use vk_core::methods::Method;
use vk_core::session::Probe;
use windows_sys::Win32::Foundation::{
    CERT_E_CN_NO_MATCH, CERT_E_EXPIRED, CERT_E_UNTRUSTEDROOT, CERT_E_WRONG_USAGE,
};
use windows_sys::Win32::Security::Cryptography::*;

use crate::transport::{connect, send_steps};

const PROBE_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const PROBE_TIMEOUT: Duration = Duration::from_millis(3500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Versions {
    Tls12,
    Tls13,
    Tls12And13,
}

/// A verified connection. `read` returns `Ok(0)` only after the server's close_notify.
/// A connection that ends without one gives `UnexpectedEof`, because data may be missing.
pub type TlsStream = StreamOwned<ClientConnection, TcpStream>;

/// Verifies the chain, expiry and host name of every connection. Sessions are never resumed,
/// because a resumed one would skip that.
#[derive(Clone, Debug)]
pub struct TlsClient {
    tls12: Arc<ClientConfig>,
    tls13: Arc<ClientConfig>,
    both: Arc<ClientConfig>,
}

impl TlsClient {
    /// Trusts what Windows trusts.
    pub fn new() -> io::Result<Self> {
        Self::with_engine(None)
    }

    /// Trusts this root certificate and no other. Every check still applies.
    pub fn with_only_root(der: &[u8]) -> io::Result<Self> {
        Self::with_engine(Some(ChainEngine::with_only_root(der)?))
    }

    // rustls deprecates ring only for its lack of post-quantum key exchange, which the original
    // does not have either. The replacement is a much larger C build.
    #[expect(deprecated)]
    fn with_engine(engine: Option<ChainEngine>) -> io::Result<Self> {
        let provider = Arc::new(ring::default_provider());
        let verifier = Arc::new(WindowsVerifier {
            engine,
            algorithms: provider.signature_verification_algorithms,
        });
        let config = |versions| {
            let builder = ClientConfig::builder_with_provider(provider.clone());
            let mut config = builder
                .with_protocol_versions(versions)
                .map_err(io::Error::other)?
                .dangerous() // rustls's name for any verifier it did not write itself.
                .with_custom_certificate_verifier(verifier.clone())
                .with_no_client_auth();
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            config.resumption = Resumption::disabled();
            Ok::<_, io::Error>(Arc::new(config))
        };
        Ok(Self {
            tls12: config(&[&TLS12])?,
            tls13: config(&[&TLS13])?,
            both: config(&[&TLS12, &TLS13])?,
        })
    }

    /// Completes a handshake on a socket from `transport::connect`. The first flight follows the
    /// plan of `method`. Without a server name, as for an IP address, it goes out unchanged.
    /// `timeout` limits every single read and write, now and later.
    pub fn handshake(
        &self,
        mut socket: TcpStream,
        host: &str,
        method: Method,
        versions: Versions,
        timeout: Duration,
    ) -> io::Result<TlsStream> {
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        let config = match versions {
            Versions::Tls12 => &self.tls12,
            Versions::Tls13 => &self.tls13,
            Versions::Tls12And13 => &self.both,
        };
        let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
        let mut connection =
            ClientConnection::new(config.clone(), name).map_err(io::Error::other)?;

        let mut hello = Vec::new();
        while connection.wants_write() {
            connection.write_tls(&mut hello)?;
        }
        send_hello(&mut socket, &hello, method)?;
        while connection.is_handshaking() {
            connection.complete_io(&mut socket)?;
        }
        Ok(StreamOwned::new(connection, socket))
    }

    /// Whether a method gets a small verified HTTPS request through, and how fast.
    pub fn probe(
        &self,
        host: &str,
        address: SocketAddrV4,
        method: Method,
        versions: Versions,
    ) -> Probe {
        let start = Instant::now();
        let Some(socket) = connect(address, PROBE_CONNECT_TIMEOUT) else {
            return Probe::NoConnect;
        };
        let request = || -> io::Result<bool> {
            let mut stream = self.handshake(socket, host, method, versions, PROBE_TIMEOUT)?;
            write!(
                stream,
                "HEAD / HTTP/1.1\r\nHost: {host}\r\nUser-Agent: VasleshKon\r\nConnection: close\r\n\r\n"
            )?;
            let mut reply = [0; 64];
            let count = stream.read(&mut reply)?;
            Ok(reply[..count].first() == Some(&b'H'))
        };
        match request() {
            Ok(true) => Probe::Passed(start.elapsed().as_millis() as u32),
            _ => Probe::Blocked,
        }
    }
}

fn send_hello(socket: &mut TcpStream, hello: &[u8], method: Method) -> io::Result<()> {
    if let Some((&header, body)) = hello.split_first_chunk::<5>()
        && usize::from(u16::from_be_bytes([header[3], header[4]])) == body.len()
        && let Some((_, name)) = parse_sni(body)
    {
        let steps = plan(method, header, body, name).ok_or(io::ErrorKind::InvalidInput)?;
        return send_steps(socket, &steps);
    }
    socket.write_all(hello)
}

/// Asks Windows about each certificate, like the original. Revocation is not checked: that would
/// need more connections, which a filtered network can stall for many seconds.
#[derive(Debug)]
struct WindowsVerifier {
    /// `None` uses the trust settings of the current user and the machine.
    engine: Option<ChainEngine>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for WindowsVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let leaf = Certificate::new(end_entity)?;
        let store = Store::new()?;
        for certificate in intermediates {
            store.add(certificate)?;
        }
        let host = server_name.to_str();
        verify_chain(self.engine.as_ref(), &leaf, &store, &host)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The error of the Windows call that just failed.
fn last_error() -> Error {
    Error::General(io::Error::last_os_error().to_string())
}

fn length(der: &[u8]) -> Result<u32, Error> {
    u32::try_from(der.len()).map_err(|_| CertificateError::BadEncoding.into())
}

struct Certificate(*const CERT_CONTEXT);

impl Certificate {
    fn new(der: &[u8]) -> Result<Self, Error> {
        let length = length(der)?;
        // SAFETY: the pointer and length describe `der`, which Windows copies.
        let context =
            unsafe { CertCreateCertificateContext(X509_ASN_ENCODING, der.as_ptr(), length) };
        if context.is_null() {
            return Err(CertificateError::BadEncoding.into());
        }
        Ok(Self(context))
    }
}

impl Drop for Certificate {
    fn drop(&mut self) {
        // SAFETY: this value owns the context.
        unsafe { CertFreeCertificateContext(self.0) };
    }
}

/// A certificate store in memory.
struct Store(HCERTSTORE);

impl Store {
    fn new() -> Result<Self, Error> {
        let flags = CERT_STORE_DEFER_CLOSE_UNTIL_LAST_FREE_FLAG;
        // SAFETY: a memory store takes no parameter.
        let store = unsafe { CertOpenStore(CERT_STORE_PROV_MEMORY, 0, 0, flags, null()) };
        if store.is_null() {
            return Err(last_error());
        }
        Ok(Self(store))
    }

    fn add(&self, der: &[u8]) -> Result<(), Error> {
        let length = length(der)?;
        // SAFETY: the store is open and the pointer and length describe `der`, which is copied.
        let added = unsafe {
            CertAddEncodedCertificateToStore(
                self.0,
                X509_ASN_ENCODING,
                der.as_ptr(),
                length,
                CERT_STORE_ADD_ALWAYS,
                null_mut(),
            )
        };
        if added == 0 {
            return Err(CertificateError::BadEncoding.into());
        }
        Ok(())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: this value owns the store. Contexts that still use it keep it alive.
        unsafe { CertCloseStore(self.0, 0) };
    }
}

/// A set of trusted roots that replaces the Windows ones.
#[derive(Debug)]
struct ChainEngine(HCERTCHAINENGINE);

// SAFETY: the handle is not tied to a thread, and Windows allows concurrent chain building.
unsafe impl Send for ChainEngine {}
// SAFETY: see above. No method changes the engine.
unsafe impl Sync for ChainEngine {}

impl ChainEngine {
    fn with_only_root(der: &[u8]) -> io::Result<Self> {
        let store = Store::new().map_err(io::Error::other)?;
        store.add(der).map_err(io::Error::other)?;
        let mut engine = null_mut();
        // SAFETY: a zeroed configuration means defaults. The engine keeps its own reference to
        // the store.
        let created = unsafe {
            let mut config: CERT_CHAIN_ENGINE_CONFIG = zeroed();
            config.cbSize = size_of::<CERT_CHAIN_ENGINE_CONFIG>() as u32;
            config.dwFlags = CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL;
            config.hExclusiveRoot = store.0;
            CertCreateCertificateChainEngine(&config, &mut engine)
        };
        // A null engine would mean the Windows roots instead of this one.
        if created == 0 || engine.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(engine))
    }
}

impl Drop for ChainEngine {
    fn drop(&mut self) {
        // SAFETY: this value owns the engine.
        unsafe { CertFreeCertificateChainEngine(self.0) };
    }
}

struct Chain(*const CERT_CHAIN_CONTEXT);

impl Drop for Chain {
    fn drop(&mut self) {
        // SAFETY: this value owns the chain.
        unsafe { CertFreeCertificateChain(self.0) };
    }
}

/// Accepts a certificate only if every check passes: the Windows rules for an HTTPS server
/// (trusted root, dates, usage and name), not an authority itself, and no problem in the chain.
fn verify_chain(
    engine: Option<&ChainEngine>,
    leaf: &Certificate,
    intermediates: &Store,
    host: &str,
) -> Result<(), Error> {
    let engine = engine.map_or(null_mut(), |engine| engine.0);
    let mut host: Vec<u16> = host.encode_utf16().chain([0]).collect();
    let mut usages = [szOID_PKIX_KP_SERVER_AUTH.cast_mut()];

    // SAFETY: zeroed parameter blocks mean defaults, and each gets its own size. All handles,
    // `host`, `usages` and `https` outlive the calls that use them. `chain` is checked for null
    // before it is read, and freed by its owner.
    let (problems, status) = unsafe {
        let mut parameters: CERT_CHAIN_PARA = zeroed();
        parameters.cbSize = size_of::<CERT_CHAIN_PARA>() as u32;
        parameters.RequestedUsage.dwType = USAGE_MATCH_TYPE_AND;
        parameters.RequestedUsage.Usage.cUsageIdentifier = usages.len() as u32;
        parameters.RequestedUsage.Usage.rgpszUsageIdentifier = usages.as_mut_ptr();
        let mut chain = null_mut();
        // A null time means now. No flags means no revocation check.
        let (time, store) = (null(), intermediates.0);
        let built = CertGetCertificateChain(
            engine,
            leaf.0,
            time,
            store,
            &parameters,
            0,
            null(),
            &mut chain,
        );
        if built == 0 || chain.is_null() {
            return Err(last_error());
        }
        let chain = Chain(chain);

        let mut https: HTTPSPolicyCallbackData = zeroed();
        https.Anonymous.cbStruct = size_of::<HTTPSPolicyCallbackData>() as u32;
        https.dwAuthType = AUTHTYPE_SERVER;
        https.pwszServerName = host.as_mut_ptr();
        // The HTTPS rules alone would accept a certificate authority as a server.
        let policies = [
            (CERT_CHAIN_POLICY_SSL, 0, (&raw mut https).cast()),
            (
                CERT_CHAIN_POLICY_BASIC_CONSTRAINTS,
                BASIC_CONSTRAINTS_CERT_CHAIN_POLICY_END_ENTITY_FLAG,
                null_mut(),
            ),
        ];
        let mut result = 0;
        for (policy, flags, extra) in policies {
            let mut parameters: CERT_CHAIN_POLICY_PARA = zeroed();
            parameters.cbSize = size_of::<CERT_CHAIN_POLICY_PARA>() as u32;
            parameters.dwFlags = flags;
            parameters.pvExtraPolicyPara = extra;
            let mut status: CERT_CHAIN_POLICY_STATUS = zeroed();
            status.cbSize = size_of::<CERT_CHAIN_POLICY_STATUS>() as u32;
            if CertVerifyCertificateChainPolicy(policy, chain.0, &parameters, &mut status) == 0 {
                return Err(last_error());
            }
            result = status.dwError;
            if result != 0 {
                break;
            }
        }
        ((*chain.0).TrustStatus.dwErrorStatus, result)
    };

    // The policy result comes first because it names the reason.
    match status as i32 {
        0 if problems == 0 => Ok(()),
        0 => Err(Error::General(format!(
            "Windows found a problem in the certificate chain (0x{problems:08X})"
        ))),
        CERT_E_CN_NO_MATCH => Err(CertificateError::NotValidForName.into()),
        CERT_E_EXPIRED => Err(CertificateError::Expired.into()),
        CERT_E_UNTRUSTEDROOT => Err(CertificateError::UnknownIssuer.into()),
        CERT_E_WRONG_USAGE => Err(CertificateError::InvalidPurpose.into()),
        code => Err(Error::General(format!(
            "Windows rejected the certificate (0x{code:08X})"
        ))),
    }
}
