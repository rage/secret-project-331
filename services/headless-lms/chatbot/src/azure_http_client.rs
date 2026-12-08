//! Transport for the Azure SDK over the shared reqwest/rustls stack. The SDK's own reqwest
//! backends pull in native-tls or ring.

use std::{collections::HashMap, str::FromStr, sync::Arc};

use azure_core::{
    Body, HttpClient, Request, Response, StatusCode, TransportOptions,
    error::{Error, ErrorKind, ResultExt},
    headers::{HeaderName, HeaderValue, Headers},
};
use futures::TryStreamExt;
use headless_lms_utils::http::base_client_builder;

#[derive(Debug)]
struct ReqwestTransport(reqwest::Client);

/// Transport options for an Azure SDK client builder.
pub(crate) fn transport_options() -> anyhow::Result<TransportOptions> {
    // Pooled idle connections make the SDK's requests hang (hyperium/hyper#2312).
    // Transparent decompression strips the Content-Length and Content-Encoding the SDK reads.
    let client = base_client_builder()
        .pool_max_idle_per_host(0)
        .no_gzip()
        .no_brotli()
        .build()?;
    Ok(TransportOptions::new(Arc::new(ReqwestTransport(client))))
}

#[async_trait::async_trait]
impl HttpClient for ReqwestTransport {
    async fn execute_request(&self, request: &Request) -> azure_core::Result<Response> {
        let url = request.url().clone();
        let method = reqwest::Method::from_str(request.method().as_ref())
            .map_kind(ErrorKind::DataConversion)?;
        let mut builder = self.0.request(method, url);
        for (name, value) in request.headers().iter() {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let builder = match request.body().clone() {
            Body::Bytes(bytes) => builder.body(bytes),
            Body::SeekableStream(stream) => builder.body(reqwest::Body::wrap_stream(stream)),
        };
        let response = builder
            .send()
            .await
            .context(ErrorKind::Io, "failed to execute request")?;

        let status = response.status().as_u16();
        let headers: HashMap<HeaderName, HeaderValue> = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    HeaderName::from(name.as_str().to_owned()),
                    HeaderValue::from(value.to_str().ok()?.to_owned()),
                ))
            })
            .collect();
        let body =
            Box::pin(response.bytes_stream().map_err(|error| {
                Error::full(ErrorKind::Io, error, "failed to read response body")
            }));

        Ok(Response::new(
            StatusCode::try_from(status).map_err(|_| {
                Error::with_message(ErrorKind::DataConversion, || {
                    format!("invalid status code {status}")
                })
            })?,
            Headers::from(headers),
            body,
        ))
    }
}
