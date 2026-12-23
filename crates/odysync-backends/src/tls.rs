//! Whom a connection may trust.
//!
//! Without administrator rights Windows decides, with the roots of the
//! computer and those of the user. With them the user's own roots do not
//! count: every program of the user can offer to add one. The proxy of the
//! user is used either way.

use reqwest::ClientBuilder;

/// The rules above for every connection of `builder`.
#[cfg(not(windows))]
pub fn trust(builder: ClientBuilder) -> ClientBuilder {
    builder
}

/// The rules above for every connection of `builder`.
#[cfg(windows)]
pub fn trust(builder: ClientBuilder) -> ClientBuilder {
    if odysync_core::platform::is_elevated() {
        computer::only(builder)
    } else {
        builder
    }
}

#[cfg(windows)]
mod computer {
    use std::sync::Arc;

    use reqwest::ClientBuilder;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::crypto::CryptoProvider;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, Error, SignatureScheme};

    pub fn only(builder: ClientBuilder) -> ClientBuilder {
        match config() {
            Ok(config) => builder.tls_backend_preconfigured(config),
            Err(e) => {
                // Building the client fails with this, and nothing is loaded.
                tracing::error!(error = %e, "no connection can be checked");
                builder.tls_backend_preconfigured(())
            }
        }
    }

    fn config() -> Result<ClientConfig, Error> {
        // The one reqwest takes as well.
        let provider = CryptoProvider::get_default()
            .cloned()
            .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
        let windows = rustls_platform_verifier::Verifier::new(provider.clone())?;
        Ok(ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Both {
                windows,
                computer: odysync_verify::computer_trusts_server,
            }))
            .with_no_client_auth())
    }

    /// Windows' own verdict, which covers the name, the dates and revocation,
    /// and then the computer's about where the certificate comes from.
    #[derive(Debug)]
    struct Both<V> {
        windows: V,
        computer: fn(&[&[u8]]) -> bool,
    }

    impl<V: ServerCertVerifier> ServerCertVerifier for Both<V> {
        fn verify_server_cert(
            &self,
            server: &CertificateDer<'_>,
            others: &[CertificateDer<'_>],
            name: &ServerName<'_>,
            ocsp: &[u8],
            now: UnixTime,
        ) -> Result<ServerCertVerified, Error> {
            let verified = self
                .windows
                .verify_server_cert(server, others, name, ocsp, now)?;
            let chain: Vec<&[u8]> = std::iter::once(server)
                .chain(others)
                .map(|c| c.as_ref())
                .collect();
            if (self.computer)(&chain) {
                Ok(verified)
            } else {
                tracing::warn!("the computer does not trust the certificate of {name:?}");
                Err(Error::InvalidCertificate(CertificateError::UnknownIssuer))
            }
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            self.windows.verify_tls12_signature(message, cert, dss)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            self.windows.verify_tls13_signature(message, cert, dss)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.windows.supported_verify_schemes()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Stands for Windows, and says yes or no to everything.
        #[derive(Debug)]
        struct Says(bool);

        impl ServerCertVerifier for Says {
            fn verify_server_cert(
                &self,
                _: &CertificateDer<'_>,
                _: &[CertificateDer<'_>],
                _: &ServerName<'_>,
                _: &[u8],
                _: UnixTime,
            ) -> Result<ServerCertVerified, Error> {
                if self.0 {
                    Ok(ServerCertVerified::assertion())
                } else {
                    Err(Error::InvalidCertificate(CertificateError::Expired))
                }
            }

            fn verify_tls12_signature(
                &self,
                _: &[u8],
                _: &CertificateDer<'_>,
                _: &DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, Error> {
                unreachable!()
            }

            fn verify_tls13_signature(
                &self,
                _: &[u8],
                _: &CertificateDer<'_>,
                _: &DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, Error> {
                unreachable!()
            }

            fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
                Vec::new()
            }
        }

        fn ask(windows: bool, computer: fn(&[&[u8]]) -> bool) -> Result<(), Error> {
            let both = Both {
                windows: Says(windows),
                computer,
            };
            let name = ServerName::try_from("example.com").unwrap();
            let (server, other) = (CertificateDer::from(vec![1]), CertificateDer::from(vec![2]));
            both.verify_server_cert(&server, &[other], &name, &[], UnixTime::now())
                .map(|_| ())
        }

        #[test]
        fn a_connection_needs_both_windows_and_the_computer() {
            // The whole chain is shown, the server's own certificate first.
            assert_eq!(ask(true, |chain| chain == [&[1u8][..], &[2]]), Ok(()));
            assert_eq!(
                ask(true, |_| false),
                Err(Error::InvalidCertificate(CertificateError::UnknownIssuer))
            );
            assert_eq!(
                ask(false, |_| true),
                Err(Error::InvalidCertificate(CertificateError::Expired))
            );
        }

        #[test]
        fn a_client_can_be_built_with_it() {
            assert!(only(ClientBuilder::new()).build().is_ok());
            // What stands in for a configuration that could not be made.
            let none = ClientBuilder::new().tls_backend_preconfigured(());
            assert!(none.build().is_err());
        }

        /// `.github/scripts/admin-rights-test.ps1` starts a server whose root
        /// only the user trusts. For machines that are thrown away.
        #[tokio::test]
        #[ignore = "needs a changed certificate store"]
        async fn a_server_only_the_user_trusts_is_refused() {
            let url = std::env::var("ODYSYNC_TEST_SERVER").unwrap();
            // Or the refusals below would prove nothing.
            let windows = ClientBuilder::new().no_proxy().build().unwrap();
            let answer = windows.get(&url).send().await.expect("Windows accepts it");
            assert_eq!(answer.text().await.unwrap(), "ok");

            assert!(odysync_core::platform::is_elevated());
            for builder in [
                only(ClientBuilder::new()),
                // What every connection of Odysync goes through.
                crate::tls::trust(ClientBuilder::new()),
            ] {
                let client = builder.no_proxy().build().unwrap();
                let refused = format!("{:?}", client.get(&url).send().await.unwrap_err());
                assert!(refused.contains("UnknownIssuer"), "{refused}");
            }
        }

        #[tokio::test]
        #[ignore = "asks real servers"]
        async fn the_publishers_are_trusted_by_the_computer() {
            let client = only(ClientBuilder::new()).build().unwrap();
            for url in [
                "https://api.github.com/",
                "https://github.com/",
                "https://www.mozilla.org/",
                "https://nodejs.org/",
                "https://www.7-zip.org/",
            ] {
                let started = std::time::Instant::now();
                let answer = client.get(url).header("User-Agent", "test").send().await;
                println!(
                    "{url}: {:?} {:?}",
                    answer.map(|a| a.status()),
                    started.elapsed()
                );
            }
            for url in [
                "https://self-signed.badssl.com/",
                "https://untrusted-root.badssl.com/",
            ] {
                assert!(client.get(url).send().await.is_err(), "{url}");
            }
            assert!(client.get("https://github.com/").send().await.is_ok());
        }
    }
}
