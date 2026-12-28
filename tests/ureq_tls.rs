use std::io::Read as _;
use std::sync::Arc;
use std::time::Duration;

use rcgen::CertifiedKey;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ureq_completes_local_https_without_a_process_default_provider() {
    assert!(rustls::crypto::CryptoProvider::get_default().is_none());

    let CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("generate test cert");
    let certificate_pem = cert.pem();
    let certificate = rustls::pki_types::CertificateDer::from(cert);
    let server_config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("AWS-LC supports the safe default TLS versions")
    .with_no_client_auth()
    .with_single_cert(
        vec![certificate],
        rustls::pki_types::PrivateKeyDer::from(signing_key),
    )
    .expect("configure local TLS server");

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind local HTTPS server");
    let address = listener.local_addr().expect("local server address");
    let server = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.expect("accept local client");
        let acceptor = TlsAcceptor::from(Arc::new(server_config));
        let mut stream = timeout(Duration::from_secs(5), acceptor.accept(socket))
            .await
            .expect("TLS handshake timed out")
            .expect("accept TLS connection");

        let mut request = Vec::new();
        loop {
            let mut buffer = [0u8; 512];
            let read = timeout(Duration::from_secs(5), stream.read(&mut buffer))
                .await
                .expect("HTTP request timed out")
                .expect("read HTTP request");
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        assert!(request.starts_with(b"GET /release HTTP/1.1\r\n"));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .expect("write HTTPS response");
    });

    let ca = ureq::tls::Certificate::from_pem(certificate_pem.as_bytes())
        .expect("parse test root certificate");
    let tls_config = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::new_with_certs(&[ca]))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls_config)
        .build()
        .into();
    let url = format!("https://127.0.0.1:{}/release", address.port());
    let body = tokio::task::spawn_blocking(move || {
        let response = agent.get(url).call().expect("local HTTPS request");
        let mut body = String::new();
        response
            .into_body()
            .into_reader()
            .read_to_string(&mut body)
            .expect("read HTTPS response body");
        body
    })
    .await
    .expect("HTTPS request task");

    server.await.expect("local HTTPS server task");
    assert_eq!(body, "ok");
}
