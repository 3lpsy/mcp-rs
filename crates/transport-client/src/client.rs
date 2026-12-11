/// All upstream and test clients use the same provider, including standalone server builds.
pub fn http_client_builder() -> reqwest::ClientBuilder {
    let _ = crate::tls_provider().install_default();
    reqwest::Client::builder()
}

pub fn http_client() -> reqwest::Client {
    http_client_builder()
        .build()
        .expect("default HTTP client configuration is invalid")
}
