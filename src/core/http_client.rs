// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only

use anyhow::{Context, Result, bail};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, rustls};
use webpki_roots::TLS_SERVER_ROOTS;

pub struct HttpResponse {
    pub status: u16,
    pub headers: http::HeaderMap,
    pub stream: HttpResponseStream,
}

pub enum HttpResponseStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

// 实现 AsyncRead
impl AsyncRead for HttpResponseStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            HttpResponseStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            HttpResponseStream::Tls(s) => Pin::new(&mut **s).poll_read(cx, buf),
        }
    }
}

// 实现 AsyncWrite (解决 write_all 报错)
impl AsyncWrite for HttpResponseStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            HttpResponseStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            HttpResponseStream::Tls(s) => Pin::new(&mut **s).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            HttpResponseStream::Plain(s) => Pin::new(s).poll_flush(cx),
            HttpResponseStream::Tls(s) => Pin::new(&mut **s).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            HttpResponseStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            HttpResponseStream::Tls(s) => Pin::new(&mut **s).poll_shutdown(cx),
        }
    }
}

pub async fn request(method: &str, url: &str, range: Option<&str>) -> Result<HttpResponse> {
    let parsed_url = url::Url::parse(url)?;
    let scheme = parsed_url.scheme();
    let host = parsed_url.host_str().context("URL 缺少主机名")?;
    let port = parsed_url
        .port_or_known_default()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    let path = if let Some(q) = parsed_url.query() {
        format!("{}?{}", parsed_url.path(), q)
    } else {
        parsed_url.path().to_string()
    };

    let tcp = TcpStream::connect((host, port)).await?;

    let mut stream = if scheme == "https" {
        let mut root_store = rustls::RootCertStore::empty();
        // webpki-roots 0.26 版本原生兼容 rustls_pki_types::TrustAnchor
        root_store.extend(TLS_SERVER_ROOTS.iter().cloned());

        let config = rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();

        let connector = TlsConnector::from(Arc::new(config));
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())?;
        let tls_stream = connector.connect(server_name, tcp).await?;
        HttpResponseStream::Tls(Box::new(tls_stream))
    } else {
        HttpResponseStream::Plain(tcp)
    };

    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: JiTuan/0.22.0\r\nConnection: close\r\n",
        method, path, host
    );
    if let Some(r) = range {
        req.push_str(&format!("Range: {}\r\n", r));
    }
    req.push_str("\r\n");

    // 这里之前报错是因为缺 AsyncWrite，现在补全了
    use tokio::io::AsyncWriteExt;
    stream.write_all(req.as_bytes()).await?;

    let mut reader = tokio::io::BufReader::new(stream);
    let mut status_line = String::new();
    use tokio::io::AsyncBufReadExt;
    reader.read_line(&mut status_line).await?;

    if status_line.is_empty() {
        bail!("服务器无响应");
    }
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("500")
        .parse()
        .unwrap_or(500);

    let mut headers = http::HeaderMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await?;
        if line == "\r\n" || line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_lowercase();
            let val = v.trim();
            if let Ok(h_name) = http::header::HeaderName::from_bytes(key.as_bytes())
                && let Ok(h_val) = http::header::HeaderValue::from_str(val)
            {
                headers.insert(h_name, h_val);
            }
        }
    }

    Ok(HttpResponse {
        status: status_code,
        headers,
        stream: reader.into_inner(),
    })
}
