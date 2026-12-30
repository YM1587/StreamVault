//! Every media tool reaches the network through this local proxy. A link that looks
//! public can redirect to, or resolve to, a device on the user's own network, and
//! playlists of segments can name one too. Checking the link alone cannot catch
//! that, so each connection is checked here and made to the address that was checked.
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use std::{
    future::pending,
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use streamvault_core::{check_host, is_public};
use tokio::{
    io::{copy, copy_bidirectional_with_sizes, AsyncReadExt, AsyncWriteExt},
    net::{lookup_host, TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
    time::timeout,
};
use url::{Host, Url};

const HEAD_LIMIT: usize = 64 * 1024;
const BUFFER: usize = 64 * 1024;

/// Why the most recent connection could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    PrivateAddress,
    UnknownHost,
    Unreachable,
    Proxy,
}

struct Shared {
    /// A development fixture, the only local server that may be reached.
    fixture: Option<(String, u16)>,
    system_proxy: Matcher,
    problem: Mutex<Option<Problem>>,
}

/// Runs for as long as the tool that uses it; dropping it closes its connections.
pub struct Gateway {
    address: SocketAddr,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

impl Gateway {
    /// `fixture` is a local test server that may be reached. Pass None for real links.
    pub async fn start(fixture: Option<&Url>) -> io::Result<Self> {
        Self::with_proxy(fixture, Matcher::from_system()).await
    }

    async fn with_proxy(fixture: Option<&Url>, system_proxy: Matcher) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            fixture: fixture.and_then(origin),
            system_proxy,
            problem: Mutex::default(),
        });
        let serving = shared.clone();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((client, _)) => {
                            let shared = serving.clone();
                            connections.spawn(async move {
                                let _ = shared.serve(client).await;
                            });
                        }
                        // For example, too many open files. Let some close first.
                        Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                    },
                    Some(_) = connections.join_next() => {}
                }
            }
        });
        Ok(Self {
            address,
            shared,
            task,
        })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn problem(&self) -> Option<Problem> {
        *self.shared.lock_problem()
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

enum Route {
    Direct(Vec<SocketAddr>),
    Proxy(Intercept),
}

/// A connection to the destination, or to an HTTP proxy that still needs the request.
struct Upstream {
    stream: TcpStream,
    http_proxy: Option<Intercept>,
}

impl Shared {
    fn lock_problem(&self) -> std::sync::MutexGuard<'_, Option<Problem>> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn serve(&self, mut client: TcpStream) -> io::Result<()> {
        client.set_nodelay(true)?;
        let Some(request) = Head::read(&mut client).await? else {
            return Ok(());
        };
        let Some((tunnel, target, url)) = request.destination() else {
            return refuse(&mut client, "400 Bad Request").await;
        };
        let upstream = match self.connect(&url).await {
            Ok(upstream) => upstream,
            Err(problem) => {
                *self.lock_problem() = Some(problem);
                let status = match problem {
                    Problem::PrivateAddress => "403 Forbidden",
                    _ => "502 Bad Gateway",
                };
                return refuse(&mut client, status).await;
            }
        };
        *self.lock_problem() = None;
        if tunnel {
            self.tunnel(client, upstream, &request, &target).await
        } else {
            forward(client, upstream, &request, &target).await
        }
    }

    async fn connect(&self, url: &Url) -> Result<Upstream, Problem> {
        let intercept = match self.route(url).await? {
            Route::Direct(addresses) => {
                return Ok(Upstream {
                    stream: dial(&addresses).await.ok_or(Problem::Unreachable)?,
                    http_proxy: None,
                })
            }
            Route::Proxy(intercept) => intercept,
        };
        let uri = intercept.uri();
        let socks = matches!(uri.scheme_str(), Some("socks5" | "socks5h"));
        if !socks && uri.scheme_str() != Some("http") {
            return Err(Problem::Proxy);
        }
        let host = uri.host().unwrap_or("").trim_matches(['[', ']']);
        let port = uri.port_u16().unwrap_or(if socks { 1080 } else { 80 });
        let addresses: Vec<_> = lookup_host((host, port))
            .await
            .map_err(|_| Problem::Proxy)?
            .collect();
        let mut stream = dial(&addresses).await.ok_or(Problem::Proxy)?;
        if socks {
            let handshake = socks5(&mut stream, url, intercept.raw_auth());
            if !matches!(
                timeout(Duration::from_secs(15), handshake).await,
                Ok(Ok(()))
            ) {
                return Err(Problem::Proxy);
            }
        }
        Ok(Upstream {
            stream,
            http_proxy: (!socks).then_some(intercept),
        })
    }

    async fn route(&self, url: &Url) -> Result<Route, Problem> {
        let fixture = self.fixture.is_some() && origin(url) == self.fixture;
        if !fixture {
            check_host(url).map_err(|_| Problem::PrivateAddress)?;
        }
        let proxy = if fixture {
            None
        } else {
            let destination = url[..url::Position::BeforePath].parse();
            destination
                .ok()
                .and_then(|uri| self.system_proxy.intercept(&uri))
        };
        let (host, port) = origin(url).ok_or(Problem::UnknownHost)?;
        let lookup = lookup_host((host.as_str(), port));
        if let Some(proxy) = proxy {
            // The proxy looks the name up itself, and this computer may be unable to.
            // Refuse only what is known to be private.
            if let Ok(Ok(mut found)) = timeout(Duration::from_secs(3), lookup).await {
                if found.any(|address| !is_public(address.ip())) {
                    return Err(Problem::PrivateAddress);
                }
            }
            return Ok(Route::Proxy(proxy));
        }
        let found: Vec<_> = lookup.await.map_err(|_| Problem::UnknownHost)?.collect();
        if found.is_empty() {
            return Err(Problem::UnknownHost);
        }
        let allowed: Vec<_> = found
            .into_iter()
            .filter(|address| fixture || is_public(address.ip()))
            .collect();
        if allowed.is_empty() {
            return Err(Problem::PrivateAddress);
        }
        Ok(Route::Direct(allowed))
    }

    async fn tunnel(
        &self,
        mut client: TcpStream,
        mut upstream: Upstream,
        request: &Head,
        target: &str,
    ) -> io::Result<()> {
        if let Some(proxy) = &upstream.http_proxy {
            let mut head = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
            head.push_str(&proxy_authorization(proxy));
            head.push_str("\r\n");
            upstream.stream.write_all(head.as_bytes()).await?;
            let reply = Head::read(&mut upstream.stream).await?;
            let accepted = reply
                .as_ref()
                .and_then(|reply| reply.start.split(' ').nth(1))
                .is_some_and(|status| status.starts_with('2'));
            let Some(reply) = reply.filter(|_| accepted) else {
                *self.lock_problem() = Some(Problem::Proxy);
                return refuse(&mut client, "502 Bad Gateway").await;
            };
            client
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await?;
            client.write_all(&reply.rest).await?;
        } else {
            client
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await?;
        }
        upstream.stream.write_all(&request.rest).await?;
        copy_bidirectional_with_sizes(&mut client, &mut upstream.stream, BUFFER, BUFFER).await?;
        Ok(())
    }
}

/// Passes on one plain HTTP request. The connection then closes, because the next
/// request on it could be for a different, unchecked server.
async fn forward(
    client: TcpStream,
    upstream: Upstream,
    request: &Head,
    target: &str,
) -> io::Result<()> {
    let method = request.start.split(' ').next().unwrap_or("GET");
    let (target, authorization) = match &upstream.http_proxy {
        Some(proxy) => (target.to_owned(), proxy_authorization(proxy)),
        None => {
            let after = target.get("http://".len()..).unwrap_or("");
            let path = after.find(['/', '?']).map_or("", |start| &after[start..]);
            let slash = if path.starts_with('/') { "" } else { "/" };
            (format!("{slash}{path}"), String::new())
        }
    };
    let head = request.closing(&format!("{method} {target} HTTP/1.1"), &authorization);
    let (mut from_client, mut to_client) = client.into_split();
    let (mut from_server, mut to_server) = upstream.stream.into_split();
    to_server.write_all(&head).await?;
    to_server.write_all(&request.rest).await?;
    let response = async {
        // An interim response, such as 100 Continue, is followed by the real one.
        while let Some(head) = Head::read(&mut from_server).await? {
            let interim = head
                .start
                .split(' ')
                .nth(1)
                .is_some_and(|s| s.starts_with('1'));
            if !interim {
                to_client.write_all(&head.closing(&head.start, "")).await?;
                to_client.write_all(&head.rest).await?;
                break;
            }
            // Only the final response matters to the tools, so interim ones are dropped.
            if !head.rest.is_empty() {
                return Err(io::Error::other(
                    "Unexpected data after an interim response",
                ));
            }
        }
        copy(&mut from_server, &mut to_client).await?;
        to_client.shutdown().await
    };
    let body = async {
        let _ = copy(&mut from_client, &mut to_server).await;
        pending::<()>().await
    };
    tokio::select! {
        result = response => result,
        () = body => Ok(()),
    }
}

async fn refuse(client: &mut TcpStream, status: &str) -> io::Result<()> {
    let reply = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    client.write_all(reply.as_bytes()).await?;
    client.shutdown().await
}

fn origin(url: &Url) -> Option<(String, u16)> {
    let host = match url.host()? {
        Host::Domain(name) => name.to_owned(),
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => ip.to_string(),
    };
    Some((host, url.port_or_known_default()?))
}

fn proxy_authorization(proxy: &Intercept) -> String {
    proxy
        .basic_auth()
        .and_then(|value| value.to_str().ok())
        .map(|value| format!("Proxy-Authorization: {value}\r\n"))
        .unwrap_or_default()
}

/// Tries each address in turn, moving on quickly while there are others left.
async fn dial(addresses: &[SocketAddr]) -> Option<TcpStream> {
    for (index, address) in addresses.iter().enumerate() {
        let last = index + 1 == addresses.len();
        let wait = Duration::from_secs(if last { 12 } else { 3 });
        if let Ok(Ok(stream)) = timeout(wait, TcpStream::connect(address)).await {
            let _ = stream.set_nodelay(true);
            return Some(stream);
        }
    }
    None
}

async fn socks5(stream: &mut TcpStream, url: &Url, auth: Option<(&str, &str)>) -> io::Result<()> {
    let rejected = || io::Error::other("The SOCKS proxy refused the connection");
    let method = if auth.is_some() { 2 } else { 0 };
    stream.write_all(&[5, 1, method]).await?;
    let mut reply = [0; 2];
    stream.read_exact(&mut reply).await?;
    if reply != [5, method] {
        return Err(rejected());
    }
    if let Some((user, password)) = auth {
        let mut message = vec![1];
        for part in [user, password] {
            message.push(u8::try_from(part.len()).map_err(|_| rejected())?);
            message.extend_from_slice(part.as_bytes());
        }
        stream.write_all(&message).await?;
        stream.read_exact(&mut reply).await?;
        if reply[1] != 0 {
            return Err(rejected());
        }
    }
    let mut message = vec![5, 1, 0];
    match url.host().ok_or_else(rejected)? {
        Host::Ipv4(ip) => {
            message.push(1);
            message.extend_from_slice(&ip.octets());
        }
        Host::Ipv6(ip) => {
            message.push(4);
            message.extend_from_slice(&ip.octets());
        }
        Host::Domain(name) => {
            message.push(3);
            message.push(u8::try_from(name.len()).map_err(|_| rejected())?);
            message.extend_from_slice(name.as_bytes());
        }
    }
    let port = url.port_or_known_default().ok_or_else(rejected)?;
    message.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&message).await?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await?;
    if reply[..2] != [5, 0] {
        return Err(rejected());
    }
    let address = match reply[3] {
        1 => 4,
        4 => 16,
        3 => usize::from(stream.read_u8().await?),
        _ => return Err(rejected()),
    };
    stream.read_exact(&mut vec![0; address + 2]).await?;
    Ok(())
}

/// The first line and headers of a request or response, and any body bytes read with them.
struct Head {
    start: String,
    headers: Vec<Vec<u8>>,
    rest: Vec<u8>,
}

impl Head {
    /// Returns None if the other side closes the connection first.
    async fn read(stream: &mut (impl AsyncReadExt + Unpin)) -> io::Result<Option<Self>> {
        let mut bytes = Vec::with_capacity(4096);
        let end = loop {
            // The end marker can be split across two reads.
            let checked = bytes.len().saturating_sub(3);
            if stream.read_buf(&mut bytes).await? == 0 {
                return Ok(None);
            }
            if let Some(end) = bytes[checked..].windows(4).position(|w| w == b"\r\n\r\n") {
                break checked + end;
            }
            if bytes.len() > HEAD_LIMIT {
                return Err(io::Error::other("Headers are too large"));
            }
        };
        let rest = bytes.split_off(end + 4);
        let mut lines = bytes[..end]
            .split(|byte| *byte == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line).to_vec());
        let start = String::from_utf8_lossy(&lines.next().unwrap_or_default()).into_owned();
        Ok(Some(Self {
            start,
            headers: lines.collect(),
            rest,
        }))
    }

    /// Whether a tunnel is wanted, the target as written, and the target as a URL.
    fn destination(&self) -> Option<(bool, String, Url)> {
        let mut parts = self.start.split(' ');
        let (method, target) = (parts.next()?, parts.next()?);
        let tunnel = method == "CONNECT";
        let url = if tunnel {
            Url::parse(&format!("https://{target}/")).ok()?
        } else {
            Url::parse(target).ok()?
        };
        let expected = if tunnel { "https" } else { "http" };
        (url.scheme() == expected && (tunnel || target.starts_with("http://")))
            .then(|| (tunnel, target.to_owned(), url))
    }

    /// Rebuilds the head with a new first line, for a connection used only once.
    fn closing(&self, start: &str, extra: &str) -> Vec<u8> {
        let mut head = format!("{start}\r\n").into_bytes();
        for header in &self.headers {
            let name = header.split(|byte| *byte == b':').next().unwrap_or(header);
            let name = String::from_utf8_lossy(name).to_ascii_lowercase();
            if !matches!(
                name.trim(),
                "connection" | "keep-alive" | "proxy-connection" | "proxy-authorization"
            ) {
                head.extend_from_slice(header);
                head.extend_from_slice(b"\r\n");
            }
        }
        head.extend_from_slice(extra.as_bytes());
        head.extend_from_slice(b"Connection: close\r\n\r\n");
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers each connection with the next reply and returns the requests it saw.
    async fn server(replies: Vec<String>) -> (Url, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move {
            let mut seen = Vec::new();
            for reply in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let head = Head::read(&mut stream).await.unwrap().unwrap();
                let mut text = head.start.clone();
                for header in &head.headers {
                    text.push('\n');
                    text.push_str(&String::from_utf8_lossy(header));
                }
                seen.push(text);
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
            seen
        });
        (url, task)
    }

    fn no_proxy() -> Matcher {
        Matcher::builder().build()
    }

    async fn ask(gateway: &Gateway, request: &str) -> String {
        let mut stream = TcpStream::connect(gateway.address).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut reply = Vec::new();
        timeout(Duration::from_secs(10), stream.read_to_end(&mut reply))
            .await
            .unwrap()
            .unwrap();
        String::from_utf8(reply).unwrap()
    }

    #[tokio::test]
    async fn refuses_private_destinations_however_they_are_named() {
        let gateway = Gateway::with_proxy(None, no_proxy()).await.unwrap();
        for request in [
            "GET http://127.0.0.1:9/ HTTP/1.1\r\n\r\n",
            "GET http://2130706433/ HTTP/1.1\r\n\r\n",
            "CONNECT 192.168.1.1:443 HTTP/1.1\r\n\r\n",
            "CONNECT [::ffff:10.0.0.1]:443 HTTP/1.1\r\n\r\n",
            "CONNECT localhost:443 HTTP/1.1\r\n\r\n",
        ] {
            assert!(
                ask(&gateway, request).await.starts_with("HTTP/1.1 403"),
                "{request}"
            );
            assert_eq!(gateway.problem(), Some(Problem::PrivateAddress));
        }
        for request in [
            "GET / HTTP/1.1\r\n\r\n",
            "GET ftp://example.com/ HTTP/1.1\r\n\r\n",
        ] {
            assert!(ask(&gateway, request).await.starts_with("HTTP/1.1 400"));
        }
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_a_private_address_is_refused() {
        // The computer's own name passes the name check but resolves to a local address.
        let name = std::process::Command::new("hostname").output().unwrap();
        let name = String::from_utf8(name.stdout).unwrap().trim().to_owned();
        let url = Url::parse(&format!("http://{name}/")).unwrap();
        let Ok(found) = lookup_host((name.as_str(), 80)).await else {
            return;
        };
        if check_host(&url).is_err() || found.into_iter().any(|a| is_public(a.ip())) {
            return;
        }
        let gateway = Gateway::with_proxy(None, no_proxy()).await.unwrap();
        let reply = ask(&gateway, &format!("CONNECT {name}:443 HTTP/1.1\r\n\r\n")).await;
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
    }

    #[tokio::test]
    async fn a_fixture_is_reachable_but_other_local_ports_are_not() {
        let reply = "HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nContent-Length: 2\r\n\r\nhi";
        let (url, seen) = server(vec![reply.into()]).await;
        let (other, _) = server(vec![reply.into()]).await;
        let gateway = Gateway::with_proxy(Some(&url), no_proxy()).await.unwrap();
        let reply = ask(&gateway, &format!("GET {other} HTTP/1.1\r\n\r\n")).await;
        assert!(reply.starts_with("HTTP/1.1 403"));
        let request =
            format!("GET {url}a?b=c HTTP/1.1\r\nRange: bytes=0-\r\nProxy-Connection: x\r\n\r\n");
        let reply = ask(&gateway, &request).await;
        assert_eq!(
            reply,
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi"
        );
        assert_eq!(gateway.problem(), None);
        assert_eq!(
            seen.await.unwrap(),
            ["GET /a?b=c HTTP/1.1\nRange: bytes=0-\nConnection: close"]
        );
    }

    #[tokio::test]
    async fn uses_the_system_proxy_and_still_refuses_private_destinations() {
        let (proxy, seen) = server(vec![
            "HTTP/1.1 200 OK\r\n\r\nplain".into(),
            "HTTP/1.1 200 Connected\r\n\r\nsecret".into(),
            "HTTP/1.1 407 Proxy Authentication Required\r\n\r\n".into(),
        ])
        .await;
        let address = format!("http://me:pw@127.0.0.1:{}", proxy.port().unwrap());
        let gateway = Gateway::with_proxy(None, Matcher::builder().all(address).build())
            .await
            .unwrap();
        let blocked = ask(&gateway, "CONNECT 10.0.0.1:443 HTTP/1.1\r\n\r\n").await;
        assert!(blocked.starts_with("HTTP/1.1 403"));
        let plain = ask(&gateway, "GET http://93.184.216.34/v HTTP/1.1\r\n\r\n").await;
        assert!(plain.ends_with("plain"));
        let tunnel = "CONNECT 93.184.216.34:443 HTTP/1.1\r\n\r\n";
        assert!(ask(&gateway, tunnel).await.ends_with("\r\n\r\nsecret"));
        assert!(ask(&gateway, tunnel).await.starts_with("HTTP/1.1 502"));
        assert_eq!(gateway.problem(), Some(Problem::Proxy));
        let seen = seen.await.unwrap();
        assert!(seen[0].starts_with("GET http://93.184.216.34/v HTTP/1.1\n"));
        assert!(seen[1].starts_with("CONNECT 93.184.216.34:443 HTTP/1.1\n"));
        assert!(seen
            .iter()
            .all(|s| s.contains("Proxy-Authorization: Basic bWU6cHc=")));
    }

    #[tokio::test]
    async fn speaks_to_a_socks_proxy() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let proxy = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut hello = [0; 3];
            stream.read_exact(&mut hello).await.unwrap();
            stream.write_all(&[5, 0]).await.unwrap();
            let mut request = [0; 10];
            stream.read_exact(&mut request).await.unwrap();
            stream
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
            stream.write_all(b"through").await.unwrap();
            request
        });
        let matcher = Matcher::builder()
            .all(format!("socks5://127.0.0.1:{port}"))
            .build();
        let gateway = Gateway::with_proxy(None, matcher).await.unwrap();
        let reply = ask(&gateway, "CONNECT 93.184.216.34:443 HTTP/1.1\r\n\r\n").await;
        assert!(reply.ends_with("\r\n\r\nthrough"), "{reply}");
        assert_eq!(proxy.await.unwrap(), [5, 1, 0, 1, 93, 184, 216, 34, 1, 187]);
    }
}
