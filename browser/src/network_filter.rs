//! Loopback-only HTTP forward proxy for Chromium page traffic. It resolves
//! every target itself, rejects protected addresses, and dials the checked
//! address directly or asks an approved upstream proxy to dial that IP.

use async_trait::async_trait;
use serde::Deserialize;
use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::{ClientConfig, RootCertStore, pki_types::ServerName};

use crate::config::{SharedConfig, WorkerConfig, normalize_proxy};
use iii_sdk::IIIClient;
use iii_sdk::protocol::CallRequest;

const MAX_HEADER_BYTES: usize = 64 * 1024;
const ROUTE_CACHE_TTL: Duration = Duration::from_secs(5);
const ROUTE_CALL_TIMEOUT: Duration = Duration::from_secs(3);

trait ProxyIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T> ProxyIo for T where T: AsyncRead + AsyncWrite + Unpin + Send {}
type ProxyStream = Box<dyn ProxyIo>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressClass {
    Host,
    Private,
    Public,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AddressClassification {
    class: AddressClass,
    reason: Option<&'static str>,
}

impl AddressClassification {
    const fn allowed() -> Self {
        Self {
            class: AddressClass::Public,
            reason: None,
        }
    }

    const fn refused(class: AddressClass, reason: &'static str) -> Self {
        Self {
            class,
            reason: Some(reason),
        }
    }

    const fn unavailable() -> Self {
        Self::refused(
            AddressClass::Unavailable,
            "host interface addresses could not be read",
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InterfaceAddress {
    address: IpAddr,
    netmask: IpAddr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InterfaceSnapshot {
    addresses: HashSet<IpAddr>,
    connected_networks: Vec<ipnet::IpNet>,
}

/// Classify a URL with the same address rules as the page filter. A failed
/// interface read or failed DNS lookup is Unavailable, never Public.
pub fn address_class(raw_url: &str) -> AddressClass {
    address_class_with_networks(raw_url, &[])
}

pub(crate) fn address_class_with_networks(
    raw_url: &str,
    block_networks: &[ipnet::IpNet],
) -> AddressClass {
    let Ok(url) = url::Url::parse(raw_url) else {
        return AddressClass::Unavailable;
    };
    let Some(raw_host) = url.host_str() else {
        return AddressClass::Unavailable;
    };
    let host = normalized_host(raw_host);
    if host == "localhost" || host.ends_with(".localhost") {
        return AddressClass::Host;
    }
    if host.ends_with(".local") {
        return AddressClass::Private;
    }
    let addresses = if let Ok(address) = host.parse::<IpAddr>() {
        vec![address]
    } else {
        let Some(port) = url.port_or_known_default() else {
            return AddressClass::Unavailable;
        };
        match (host.as_str(), port).to_socket_addrs() {
            Ok(addresses) => addresses.map(|address| address.ip()).collect(),
            Err(_) => return AddressClass::Unavailable,
        }
    };
    if addresses.is_empty() {
        return AddressClass::Unavailable;
    }
    let interfaces = system_interface_snapshot().ok();
    let mut saw_private = false;
    let mut saw_unavailable = false;
    for address in addresses {
        match classify_ip(address, interfaces.as_ref(), block_networks, true, false).class {
            AddressClass::Host => return AddressClass::Host,
            AddressClass::Private => saw_private = true,
            AddressClass::Unavailable => saw_unavailable = true,
            AddressClass::Public => {}
        }
    }
    if saw_private {
        AddressClass::Private
    } else if saw_unavailable {
        AddressClass::Unavailable
    } else {
        AddressClass::Public
    }
}

fn in_v4(address: &Ipv4Addr, network: &str) -> bool {
    network
        .parse::<ipnet::Ipv4Net>()
        .is_ok_and(|net| net.contains(address))
}

fn in_v6(address: &Ipv6Addr, network: &str) -> bool {
    network
        .parse::<ipnet::Ipv6Net>()
        .is_ok_and(|net| net.contains(address))
}

fn embedded_v4(address: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(address) = address.to_ipv4_mapped() {
        return Some(address);
    }
    let octets = address.octets();
    let compatible = octets[..12] == [0; 12]
        && address != Ipv6Addr::UNSPECIFIED
        && address != Ipv6Addr::LOCALHOST;
    let nat64 = octets[..12] == [0x00, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0];
    (compatible || nat64).then(|| Ipv4Addr::new(octets[12], octets[13], octets[14], octets[15]))
}

pub(crate) fn is_loopback_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address.is_loopback(),
        IpAddr::V6(address) => {
            address.is_loopback() || embedded_v4(address).is_some_and(|v4| v4.is_loopback())
        }
    }
}

fn normalized_host(raw: &str) -> String {
    let host = raw.trim_start_matches('[').trim_end_matches(']');
    let address = host.split_once('%').map_or(host, |(address, _)| address);
    address
        .parse::<IpAddr>()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| host.trim_end_matches('.').to_ascii_lowercase())
}

/// Build exact interface addresses and directly connected prefixes from a
/// table. A `/0` mask is ignored as a default route, while `/32` and `/128`
/// remain exact-address prefixes.
fn interface_snapshot_from(table: &[InterfaceAddress]) -> Result<InterfaceSnapshot, String> {
    let mut addresses = HashSet::new();
    let mut connected_networks = Vec::new();
    for interface in table {
        addresses.insert(interface.address);
        let network = ipnet::IpNet::with_netmask(interface.address, interface.netmask)
            .map_err(|error| format!("invalid interface netmask: {error}"))?;
        if network.prefix_len() != 0 {
            connected_networks.push(network);
        }
    }
    Ok(InterfaceSnapshot {
        addresses,
        connected_networks,
    })
}

fn system_interface_snapshot() -> io::Result<InterfaceSnapshot> {
    let table = if_addrs::get_if_addrs()?
        .into_iter()
        .map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) => InterfaceAddress {
                address: IpAddr::V4(address.ip),
                netmask: IpAddr::V4(address.netmask),
            },
            if_addrs::IfAddr::V6(address) => InterfaceAddress {
                address: IpAddr::V6(address.ip),
                netmask: IpAddr::V6(address.netmask),
            },
        })
        .collect::<Vec<_>>();
    if table.is_empty() {
        return Err(io::Error::other("no interface addresses were found"));
    }
    interface_snapshot_from(&table)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn classify_ip(
    address: IpAddr,
    interfaces: Option<&InterfaceSnapshot>,
    block_networks: &[ipnet::IpNet],
    check_host_networks: bool,
    allowlisted: bool,
) -> AddressClassification {
    if let IpAddr::V6(v6) = address
        && in_v6(&v6, "64:ff9b:1::/48")
    {
        return AddressClassification::refused(
            AddressClass::Private,
            "local-use NAT64 address is blocked",
        );
    }

    if operator_network_contains(address, block_networks) {
        return AddressClassification::refused(
            AddressClass::Private,
            "operator-blocked network is blocked",
        );
    }

    if let IpAddr::V6(v6) = address
        && let Some(v4) = embedded_v4(v6)
    {
        return classify_ip(
            IpAddr::V4(v4),
            interfaces,
            block_networks,
            check_host_networks,
            allowlisted,
        );
    }

    if matches!(address, IpAddr::V4(v4) if in_v4(&v4, "192.0.0.0/24")) {
        return AddressClassification::refused(
            AddressClass::Private,
            "protocol-assignment address is blocked",
        );
    }

    if check_host_networks
        && !allowlisted
        && interfaces.is_some_and(|interfaces| interfaces.addresses.contains(&address))
    {
        return AddressClassification::refused(
            AddressClass::Host,
            "host interface address is blocked",
        );
    }

    if check_host_networks && !allowlisted {
        let static_classification = match address {
            IpAddr::V4(v4) if v4.is_loopback() => Some(AddressClassification::refused(
                AddressClass::Host,
                "loopback address is blocked",
            )),
            IpAddr::V4(v4) if in_v4(&v4, "0.0.0.0/8") => Some(AddressClassification::refused(
                AddressClass::Host,
                "unspecified address is blocked",
            )),
            IpAddr::V4(v4) if v4.is_link_local() => Some(AddressClassification::refused(
                AddressClass::Private,
                "link-local address is blocked",
            )),
            IpAddr::V4(v4) if v4.is_private() || in_v4(&v4, "100.64.0.0/10") => {
                Some(AddressClassification::refused(
                    AddressClass::Private,
                    "private network address is blocked",
                ))
            }
            IpAddr::V6(v6) if v6.is_loopback() => Some(AddressClassification::refused(
                AddressClass::Host,
                "loopback address is blocked",
            )),
            IpAddr::V6(v6) if v6.is_unspecified() => Some(AddressClassification::refused(
                AddressClass::Host,
                "unspecified address is blocked",
            )),
            IpAddr::V6(v6) if in_v6(&v6, "fe80::/10") => Some(AddressClassification::refused(
                AddressClass::Private,
                "link-local address is blocked",
            )),
            IpAddr::V6(v6) if in_v6(&v6, "fc00::/7") => Some(AddressClassification::refused(
                AddressClass::Private,
                "private network address is blocked",
            )),
            IpAddr::V6(v6) if in_v6(&v6, "2002::/16") || in_v6(&v6, "2001::/32") => {
                Some(AddressClassification::refused(
                    AddressClass::Private,
                    "IPv6 transition address is blocked",
                ))
            }
            _ => None,
        };
        if let Some(classification) = static_classification {
            return classification;
        }
        let Some(interfaces) = interfaces else {
            return AddressClassification::unavailable();
        };
        if interfaces
            .connected_networks
            .iter()
            .any(|network| network.contains(&address))
        {
            return AddressClassification::refused(
                AddressClass::Private,
                "directly connected network address is blocked",
            );
        }
    }
    AddressClassification::allowed()
}

fn operator_network_contains(address: IpAddr, block_networks: &[ipnet::IpNet]) -> bool {
    if block_networks
        .iter()
        .any(|network| network.contains(&address))
    {
        return true;
    }
    matches!(address, IpAddr::V6(v6) if embedded_v4(v6).is_some_and(|v4| {
        block_networks
            .iter()
            .any(|network| network.contains(&IpAddr::V4(v4)))
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HostPort {
    host: String,
    port: u16,
}

/// Normalize the config's exact `host:port` allow entry.
pub fn normalize_host_port(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let authority_port = if raw.starts_with('[') {
        raw.rsplit_once("]:").map(|(_, port)| port)
    } else {
        raw.rsplit_once(':').map(|(_, port)| port)
    }
    .ok_or_else(host_port_shape)?;
    let port = authority_port
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(host_port_shape)?;
    let url = url::Url::parse(&format!("http://{raw}")).map_err(|_| host_port_shape())?;
    if url.username() != ""
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port_or_known_default() != Some(port)
    {
        return Err(host_port_shape());
    }
    let host = url.host_str().map(normalized_host).unwrap_or_default();
    if host.is_empty() {
        return Err(host_port_shape());
    }
    let authority_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Ok(format!("{authority_host}:{port}"))
}

fn host_port_shape() -> String {
    "expected an exact host:port entry (bracket IPv6 addresses)".to_string()
}

fn parse_host_port(raw: &str) -> Result<HostPort, String> {
    let normalized = normalize_host_port(raw)?;
    let url = url::Url::parse(&format!("http://{normalized}")).map_err(|_| host_port_shape())?;
    Ok(HostPort {
        host: normalized_host(url.host_str().ok_or_else(host_port_shape)?),
        port: url.port_or_known_default().ok_or_else(host_port_shape)?,
    })
}

#[derive(Clone)]
enum SettingsSource {
    Shared {
        config: SharedConfig,
        host_exception_seen: Arc<std::sync::atomic::AtomicBool>,
    },
    Fixed(FilterSettings),
}

impl SettingsSource {
    fn filter_settings(&self) -> FilterSettings {
        match self {
            Self::Shared {
                config,
                host_exception_seen,
            } => {
                let config = config.load();
                if !config.host_exceptions.is_empty() {
                    host_exception_seen.store(true, Ordering::Relaxed);
                }
                let mut settings = FilterSettings::from_config(&config);
                settings.block_host_networks |= host_exception_seen.load(Ordering::Relaxed);
                settings
            }
            Self::Fixed(settings) => settings.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct FilterSettings {
    block_host_networks: bool,
    block_networks: Vec<ipnet::IpNet>,
    allow_host_networks: Vec<HostPort>,
    allowed_proxies: Vec<String>,
    route_resolver: Option<String>,
}

impl FilterSettings {
    fn from_config(config: &WorkerConfig) -> Self {
        Self {
            block_host_networks: config.block_host_networks,
            block_networks: config
                .block_networks
                .iter()
                .filter_map(|entry| entry.parse().ok())
                .collect(),
            allow_host_networks: config
                .allow_host_networks
                .iter()
                .filter_map(|entry| parse_host_port(entry).ok())
                .collect(),
            allowed_proxies: config
                .allowed_proxies
                .iter()
                .filter_map(|entry| normalize_proxy(entry).ok())
                .collect(),
            route_resolver: config.route_resolver.clone(),
        }
    }

    fn allows(&self, target: &RequestTarget) -> bool {
        self.allow_host_networks
            .iter()
            .any(|entry| entry.port == target.port && entry.host == target.host)
    }
}

#[async_trait]
trait Resolver: Send + Sync {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, String>;
}

struct SystemResolver;

#[async_trait]
impl Resolver for SystemResolver {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
        if let Ok(address) = host.parse::<IpAddr>() {
            return Ok(vec![SocketAddr::new(address, port)]);
        }
        tokio::net::lookup_host((host, port))
            .await
            .map(|addresses| addresses.collect())
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "via", rename_all = "lowercase", deny_unknown_fields)]
enum RouteDecision {
    Engine,
    Route {
        #[serde(rename = "route")]
        _route: String,
        proxy: String,
    },
    Refused {
        #[serde(rename = "route")]
        _route: String,
        reason: String,
    },
}

fn decode_route_decision(value: serde_json::Value) -> Result<RouteDecision, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "route resolver answer must be an object".to_string())?;
    let via = object
        .get("via")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "route resolver answer must name `via`".to_string())?;
    let expected_fields: &[&str] = match via {
        "engine" => &["via"],
        "route" => &["via", "route", "proxy"],
        "refused" => &["via", "route", "reason"],
        _ => return Err("route resolver answer has an unknown `via` value".to_string()),
    };
    if object.len() != expected_fields.len()
        || expected_fields
            .iter()
            .any(|field| !object.contains_key(*field))
    {
        return Err("route resolver answer has missing or unknown fields".to_string());
    }
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[async_trait]
trait RouteLookup: Send + Sync {
    async fn lookup(&self, function_id: &str, host: &str) -> Result<RouteDecision, String>;
}

struct IiiRouteLookup {
    client: Arc<IIIClient>,
}

#[async_trait]
impl RouteLookup for IiiRouteLookup {
    async fn lookup(&self, function_id: &str, host: &str) -> Result<RouteDecision, String> {
        let response = self
            .client
            .call(CallRequest {
                function_id: function_id.to_string(),
                payload: serde_json::json!({ "host": host }),
                action: None,
                timeout_ms: Some(ROUTE_CALL_TIMEOUT.as_millis() as u64),
            })
            .await
            .map_err(|error| error.to_string())?;
        decode_route_decision(response)
    }
}

#[derive(Clone)]
struct CachedRoute {
    decision: RouteDecision,
    expires_at: Instant,
}

#[derive(Debug)]
struct RouteSelection {
    upstream: Option<UpstreamProxy>,
    cache_key: Option<String>,
}

/// A loopback-only filtering proxy that rejects protected destinations.
pub struct NetworkFilter {
    address: SocketAddr,
    settings: SettingsSource,
    refusals: Arc<AtomicU64>,
    host_exception_seen: Option<Arc<AtomicBool>>,
    resolver: Arc<dyn Resolver>,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

impl NetworkFilter {
    pub async fn start_shared(
        config: SharedConfig,
        client: Arc<IIIClient>,
        upstream: Option<&str>,
        bypass: Option<&str>,
    ) -> Result<Arc<Self>, String> {
        let host_exception_seen =
            Arc::new(AtomicBool::new(!config.load().host_exceptions.is_empty()));
        Self::start(
            SettingsSource::Shared {
                config,
                host_exception_seen,
            },
            upstream,
            bypass,
            None,
            Some(Arc::new(IiiRouteLookup { client })),
            Arc::new(SystemResolver),
        )
        .await
    }

    pub(crate) async fn start_for_config(
        config: &WorkerConfig,
        client: Option<Arc<IIIClient>>,
        upstream: Option<&str>,
        bypass: Option<&str>,
        strict_ssrf: Option<crate::ssrf::SsrfPolicy>,
    ) -> Result<Arc<Self>, String> {
        let route_lookup = match (config.route_resolver.is_some(), client) {
            (true, Some(client)) => {
                Some(Arc::new(IiiRouteLookup { client }) as Arc<dyn RouteLookup>)
            }
            (true, None) => {
                return Err("route_resolver needs the iii client".to_string());
            }
            (false, _) => None,
        };
        Self::start(
            SettingsSource::Fixed(FilterSettings::from_config(config)),
            upstream,
            bypass,
            strict_ssrf,
            route_lookup,
            Arc::new(SystemResolver),
        )
        .await
    }

    async fn start(
        settings: SettingsSource,
        upstream: Option<&str>,
        bypass: Option<&str>,
        strict_ssrf: Option<crate::ssrf::SsrfPolicy>,
        route_lookup: Option<Arc<dyn RouteLookup>>,
        resolver: Arc<dyn Resolver>,
    ) -> Result<Arc<Self>, String> {
        let _ = system_interface_snapshot()
            .map_err(|error| format!("reading local interface addresses: {error}"))?;
        let upstream = upstream.map(UpstreamProxy::parse).transpose()?;
        let refusals = Arc::new(AtomicU64::new(0));
        let host_exception_seen = match &settings {
            SettingsSource::Shared {
                host_exception_seen,
                ..
            } => Some(host_exception_seen.clone()),
            SettingsSource::Fixed(_) => None,
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| format!("starting browser host network filter: {error}"))?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("reading browser host network filter address: {error}"))?;
        let (stop, mut stopped) = oneshot::channel();
        let filter_resolver = resolver.clone();
        let filter_settings = settings.clone();
        let runtime = Arc::new(FilterRuntime {
            settings,
            upstream,
            bypass: bypass.map(str::to_string),
            strict_ssrf,
            route_lookup,
            routes: tokio::sync::Mutex::new(std::collections::HashMap::new()),
            resolver,
            refusals: refusals.clone(),
        });
        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut stopped => break,
                    accepted = listener.accept() => match accepted {
                        Ok((client, _)) => {
                            let runtime = runtime.clone();
                            tokio::spawn(async move { handle(client, runtime).await; });
                        }
                        Err(_) => break,
                    }
                }
            }
        });
        Ok(Arc::new(Self {
            address,
            settings: filter_settings,
            refusals,
            host_exception_seen,
            resolver: filter_resolver,
            stop: Some(stop),
            task,
        }))
    }

    pub fn proxy_url(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn refusals(&self) -> u64 {
        self.refusals.load(Ordering::Relaxed)
    }

    /// Resolve a host exception through the same resolver and interface
    /// snapshot used by the page filter. Only a host interface address is
    /// accepted; loopback is accepted only for a literal loopback origin.
    pub(crate) async fn resolve_hub_address(
        &self,
        host: &str,
        port: u16,
        allow_loopback: bool,
    ) -> Result<IpAddr, ()> {
        let resolved = self.resolver.resolve(host, port).await.map_err(|_| ())?;
        let Some(first) = resolved.first() else {
            return Err(());
        };
        let interfaces = system_interface_snapshot().map_err(|_| ())?;
        let settings = self.settings.filter_settings();
        for address in &resolved {
            if !Self::hub_address_allowed(
                address.ip(),
                &interfaces,
                &settings.block_networks,
                allow_loopback,
            ) {
                return Err(());
            }
        }
        Ok(first.ip())
    }

    fn hub_address_allowed(
        address: IpAddr,
        interfaces: &InterfaceSnapshot,
        block_networks: &[ipnet::IpNet],
        allow_loopback: bool,
    ) -> bool {
        // Apply the same unconditional and operator network refusals as the
        // page filter before the hub's narrow interface-address exception.
        if classify_ip(address, Some(interfaces), block_networks, false, true)
            .reason
            .is_some()
        {
            return false;
        }

        if is_loopback_address(address) {
            return allow_loopback;
        }

        interfaces.addresses.contains(&address)
            || matches!(address, IpAddr::V6(v6) if embedded_v4(v6)
                .is_some_and(|v4| interfaces.addresses.contains(&IpAddr::V4(v4))))
    }

    /// Keep host destinations blocked for this browser process after an
    /// exception tab has been granted, even if its config entry is removed.
    pub(crate) fn retain_host_block(&self) {
        if let Some(host_exception_seen) = &self.host_exception_seen {
            host_exception_seen.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }
}

impl Drop for NetworkFilter {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.task.abort();
    }
}

struct FilterRuntime {
    settings: SettingsSource,
    upstream: Option<UpstreamProxy>,
    bypass: Option<String>,
    strict_ssrf: Option<crate::ssrf::SsrfPolicy>,
    route_lookup: Option<Arc<dyn RouteLookup>>,
    routes: tokio::sync::Mutex<std::collections::HashMap<String, CachedRoute>>,
    resolver: Arc<dyn Resolver>,
    refusals: Arc<AtomicU64>,
}

impl FilterRuntime {
    fn settings(&self) -> FilterSettings {
        self.settings.filter_settings()
    }

    async fn route_for(&self, host: &str) -> Result<RouteSelection, ProxyError> {
        if let Some(upstream) = &self.upstream {
            return Ok(RouteSelection {
                upstream: Some(upstream.clone()),
                cache_key: None,
            });
        }
        let settings = self.settings();
        let Some(function_id) = settings.route_resolver else {
            return Ok(RouteSelection {
                upstream: None,
                cache_key: None,
            });
        };
        let cache_key = format!("{function_id}\0{host}");
        let decision = {
            let mut routes = self.routes.lock().await;
            let now = Instant::now();
            routes.retain(|_, cached| cached.expires_at > now);
            routes.get(&cache_key).map(|cached| cached.decision.clone())
        };
        let decision = if let Some(decision) = decision {
            decision
        } else {
            let resolver = self
                .route_lookup
                .as_ref()
                .ok_or_else(|| ProxyError::new("403 Forbidden", "route resolver is unavailable"))?;
            let response =
                tokio::time::timeout(ROUTE_CALL_TIMEOUT, resolver.lookup(&function_id, host))
                    .await
                    .map_err(|_| ProxyError::new("403 Forbidden", "route resolver timed out"))?
                    .map_err(|_| ProxyError::new("403 Forbidden", "route resolver call failed"))?;
            {
                let mut routes = self.routes.lock().await;
                routes.insert(
                    cache_key.clone(),
                    CachedRoute {
                        decision: response.clone(),
                        expires_at: Instant::now() + ROUTE_CACHE_TTL,
                    },
                );
            }
            response
        };
        match decision {
            RouteDecision::Engine => Ok(RouteSelection {
                upstream: None,
                cache_key: None,
            }),
            RouteDecision::Route { proxy, .. } => {
                let normalized = normalize_proxy(&proxy).map_err(|_| {
                    ProxyError::new("403 Forbidden", "route resolver selected an invalid proxy")
                })?;
                if !settings
                    .allowed_proxies
                    .iter()
                    .any(|entry| entry == &normalized)
                {
                    return Err(ProxyError::new(
                        "403 Forbidden",
                        "route resolver selected a proxy outside `allowed_proxies`",
                    ));
                }
                let upstream = UpstreamProxy::parse(&normalized)
                    .map_err(|_| ProxyError::new("403 Forbidden", "route proxy is invalid"))?;
                Ok(RouteSelection {
                    upstream: Some(upstream),
                    cache_key: Some(cache_key),
                })
            }
            RouteDecision::Refused { reason, .. } => {
                let reason = reason
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(160)
                    .collect::<String>();
                Err(ProxyError::new(
                    "403 Forbidden",
                    if reason.is_empty() {
                        "route resolver refused this host".to_string()
                    } else {
                        format!("route resolver refused this host: {reason}")
                    },
                ))
            }
        }
    }

    async fn invalidate_route(&self, cache_key: &str) {
        self.routes.lock().await.remove(cache_key);
    }
}

#[derive(Debug, Clone)]
struct UpstreamProxy {
    scheme: String,
    host: String,
    port: u16,
}

impl UpstreamProxy {
    fn parse(raw: &str) -> Result<Self, String> {
        let normalized = normalize_proxy(raw)?;
        let url = url::Url::parse(&normalized).map_err(|_| "invalid upstream proxy".to_string())?;
        Ok(Self {
            scheme: url.scheme().to_string(),
            host: normalized_host(url.host_str().ok_or("invalid upstream proxy")?),
            port: url
                .port_or_known_default()
                .ok_or("invalid upstream proxy")?,
        })
    }
}

#[derive(Debug)]
struct ProxyError {
    status: &'static str,
    reason: String,
}

impl ProxyError {
    fn new(status: &'static str, reason: impl Into<String>) -> Self {
        Self {
            status,
            reason: reason.into(),
        }
    }
}

async fn handle(mut client: TcpStream, runtime: Arc<FilterRuntime>) {
    if let Err(error) = proxy(&mut client, &runtime).await {
        // A 503 here is the fail-closed refusal when host addresses cannot be
        // read; it is a refusal like a 403 and counts the same.
        if error.status.starts_with("403") || error.status.starts_with("503") {
            runtime.refusals.fetch_add(1, Ordering::Relaxed);
        }
        let body = format!("browser host network filter: {}\n", error.reason);
        let _ = client.write_all(format!(
            "HTTP/1.1 {}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            error.status,
            body.len(),
        ).as_bytes()).await;
    }
}

/// The host's interface addresses and connected prefixes read for this
/// request, or a refusal when they cannot be read.
fn host_interfaces_or_refuse() -> Result<InterfaceSnapshot, ProxyError> {
    system_interface_snapshot().map_err(|_| {
        ProxyError::new(
            "503 Service Unavailable",
            "host interface addresses could not be read",
        )
    })
}

async fn proxy(client: &mut TcpStream, runtime: &FilterRuntime) -> Result<(), ProxyError> {
    let request = read_head(client).await?;
    let split = request
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
        .ok_or_else(|| ProxyError::new("400 Bad Request", "incomplete request headers"))?;
    let head = std::str::from_utf8(&request[..split])
        .map_err(|_| ProxyError::new("400 Bad Request", "request headers are not UTF-8"))?;
    let first_end = head
        .find("\r\n")
        .ok_or_else(|| ProxyError::new("400 Bad Request", "missing request line"))?;
    let mut request_line = head[..first_end].split_whitespace();
    let method = request_line.next().unwrap_or_default();
    let raw_target = request_line.next().unwrap_or_default();
    let version = request_line.next().unwrap_or_default();
    if request_line.next().is_some() || !version.starts_with("HTTP/") {
        return Err(ProxyError::new("400 Bad Request", "invalid request line"));
    }
    let parsed = RequestTarget::parse(method, raw_target)
        .map_err(|reason| ProxyError::new("400 Bad Request", reason))?;
    let body = request_body(head, first_end)?;
    let websocket = parsed.websocket
        || head[first_end + 2..].split("\r\n").any(|line| {
            line.split_once(':').is_some_and(|(name, value)| {
                name.eq_ignore_ascii_case("upgrade")
                    && value.trim().eq_ignore_ascii_case("websocket")
            })
        });
    let settings = runtime.settings();
    let allowlisted = settings.allows(&parsed);
    let resolved = resolve_target(&parsed, runtime, &settings, allowlisted).await?;
    // Ordinary protected destinations are refused before route lookup. Exact
    // host exceptions can continue only to the direct-route decision; the
    // upstream check below still prevents them from reaching another proxy.
    let route = runtime.route_for(&parsed.host).await?;
    let use_upstream = route.upstream.is_some()
        && !bypass_matches(runtime.bypass.as_deref(), &parsed.host, parsed.port);
    if use_upstream {
        let interfaces = host_interfaces_or_refuse()?;
        for address in &resolved {
            if let Some(reason) = classify_ip(
                *address,
                Some(&interfaces),
                &settings.block_networks,
                true,
                false,
            )
            .reason
            {
                return Err(ProxyError::new(
                    "403 Forbidden",
                    format!("protected destination cannot be sent to an upstream proxy: {reason}"),
                ));
            }
        }
    }

    if parsed.connect {
        let mut upstream = if use_upstream {
            match connect_upstream_tunnel(
                route.upstream.as_ref().expect("upstream selected"),
                resolved[0],
                parsed.port,
                runtime.resolver.as_ref(),
            )
            .await
            {
                Ok(upstream) => upstream,
                Err(error) => {
                    invalidate_cached_route(runtime, &route).await;
                    return Err(error);
                }
            }
        } else {
            Box::new(connect_direct(&resolved, parsed.port).await?) as ProxyStream
        };
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(|error| ProxyError::new("502 Bad Gateway", error.to_string()))?;
        if request.len() > split
            && let Err(error) = upstream.write_all(&request[split..]).await
        {
            invalidate_cached_route(runtime, &route).await;
            return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
        }
        if let Err(error) = tokio::io::copy_bidirectional(client, &mut upstream).await {
            invalidate_cached_route(runtime, &route).await;
            return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
        }
        return Ok(());
    }

    let mut upstream = if use_upstream {
        match connect_upstream_request(
            route.upstream.as_ref().expect("upstream selected"),
            &parsed,
            resolved[0],
            runtime.resolver.as_ref(),
        )
        .await
        {
            Ok(upstream) => upstream,
            Err(error) => {
                invalidate_cached_route(runtime, &route).await;
                return Err(error);
            }
        }
    } else {
        Box::new(connect_direct(&resolved, parsed.port).await?) as ProxyStream
    };
    let via_http_proxy = route
        .upstream
        .as_ref()
        .is_some_and(|proxy| use_upstream && matches!(proxy.scheme.as_str(), "http" | "https"));
    let forwarded = forwarded_request(head, first_end, &parsed, resolved[0], via_http_proxy)?;
    if let Err(error) = upstream.write_all(forwarded.as_bytes()).await {
        invalidate_cached_route(runtime, &route).await;
        return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
    }
    if request.len() > split
        && websocket
        && let Err(error) = upstream.write_all(&request[split..]).await
    {
        invalidate_cached_route(runtime, &route).await;
        return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
    }
    if websocket {
        if let Err(error) = tokio::io::copy_bidirectional(client, &mut upstream).await {
            invalidate_cached_route(runtime, &route).await;
            return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
        }
    } else {
        if let Err(error) =
            forward_request_body(client, &mut upstream, &request[split..], body).await
        {
            invalidate_cached_route(runtime, &route).await;
            return Err(error);
        }
        // HTTP body framing and `Connection: close` already delimit this
        // request. Keep the write side open while reading the response:
        // some upstream proxies treat an early FIN as an aborted request.
        if let Err(error) = tokio::io::copy(&mut upstream, client).await {
            invalidate_cached_route(runtime, &route).await;
            return Err(ProxyError::new("502 Bad Gateway", error.to_string()));
        }
    }
    Ok(())
}

async fn invalidate_cached_route(runtime: &FilterRuntime, route: &RouteSelection) {
    if let Some(cache_key) = &route.cache_key {
        runtime.invalidate_route(cache_key).await;
    }
}

async fn resolve_target(
    target: &RequestTarget,
    runtime: &FilterRuntime,
    settings: &FilterSettings,
    allowlisted: bool,
) -> Result<Vec<IpAddr>, ProxyError> {
    let resolved = runtime
        .resolver
        .resolve(&target.host, target.port)
        .await
        .map_err(|_| ProxyError::new("502 Bad Gateway", "destination name could not be resolved"))?
        .into_iter()
        .map(|address| address.ip())
        .collect::<Vec<_>>();
    if resolved.is_empty() {
        return Err(ProxyError::new(
            "502 Bad Gateway",
            "destination name has no addresses",
        ));
    }
    // Read the host's addresses for every request while blocking is on, even
    // an allowlisted one: a filter that cannot see them refuses everything.
    let interfaces = if settings.block_host_networks {
        Some(host_interfaces_or_refuse()?)
    } else {
        None
    };
    for address in &resolved {
        if let Some(reason) = classify_ip(
            *address,
            interfaces.as_ref(),
            &settings.block_networks,
            settings.block_host_networks,
            allowlisted,
        )
        .reason
        {
            return Err(ProxyError::new("403 Forbidden", reason));
        }
    }
    if let Some(policy) = runtime.strict_ssrf {
        for address in &resolved {
            if let Some(reason) = crate::ssrf::check_ip(*address, &policy) {
                return Err(ProxyError::new(
                    "403 Forbidden",
                    format!("blocked {reason}"),
                ));
            }
        }
    }
    Ok(resolved)
}

async fn connect_direct(addresses: &[IpAddr], port: u16) -> Result<TcpStream, ProxyError> {
    for address in addresses {
        if let Ok(stream) = TcpStream::connect(SocketAddr::new(*address, port)).await {
            return Ok(stream);
        }
    }
    Err(ProxyError::new(
        "502 Bad Gateway",
        "destination connection failed",
    ))
}

#[derive(Debug, Clone, Copy)]
enum RequestBody {
    None,
    Length(u64),
    Chunked,
}

fn request_body(head: &str, first_end: usize) -> Result<RequestBody, ProxyError> {
    let mut content_length = None;
    let mut transfer_encoding = None;
    for line in head[first_end + 2..].split("\r\n") {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| ProxyError::new("400 Bad Request", "malformed request header"))?;
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err(ProxyError::new(
                    "400 Bad Request",
                    "duplicate Content-Length headers are refused",
                ));
            }
            content_length = Some(value.trim().parse::<u64>().map_err(|_| {
                ProxyError::new("400 Bad Request", "invalid Content-Length header")
            })?);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if transfer_encoding.is_some() {
                return Err(ProxyError::new(
                    "400 Bad Request",
                    "duplicate Transfer-Encoding headers are refused",
                ));
            }
            transfer_encoding = Some(value.trim().to_ascii_lowercase());
        }
    }
    match (content_length, transfer_encoding.as_deref()) {
        (Some(_), Some(_)) => Err(ProxyError::new(
            "400 Bad Request",
            "Content-Length and Transfer-Encoding cannot appear together",
        )),
        (_, Some("chunked")) => Ok(RequestBody::Chunked),
        (_, Some(_)) => Err(ProxyError::new(
            "400 Bad Request",
            "only chunked Transfer-Encoding is supported",
        )),
        (Some(length), None) => Ok(if length == 0 {
            RequestBody::None
        } else {
            RequestBody::Length(length)
        }),
        (None, None) => Ok(RequestBody::None),
    }
}

async fn forward_request_body(
    client: &mut TcpStream,
    upstream: &mut ProxyStream,
    prefix: &[u8],
    body: RequestBody,
) -> Result<(), ProxyError> {
    match body {
        RequestBody::None => Ok(()),
        RequestBody::Length(length) => {
            let mut reader = std::io::Cursor::new(prefix).chain(client);
            copy_exact(&mut reader, upstream, length).await
        }
        RequestBody::Chunked => {
            let reader = std::io::Cursor::new(prefix).chain(client);
            let mut reader = tokio::io::BufReader::new(reader);
            let mut total = 0usize;
            loop {
                let line = read_chunk_line(&mut reader, &mut total).await?;
                let line_text = std::str::from_utf8(&line)
                    .map_err(|_| ProxyError::new("400 Bad Request", "chunk size is not ASCII"))?;
                if !line_text.ends_with("\r\n") {
                    return Err(ProxyError::new(
                        "400 Bad Request",
                        "invalid chunk size line",
                    ));
                }
                let size = line_text[..line_text.len() - 2]
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim();
                let size = u64::from_str_radix(size, 16)
                    .map_err(|_| ProxyError::new("400 Bad Request", "invalid chunk size"))?;
                upstream
                    .write_all(&line)
                    .await
                    .map_err(|error| ProxyError::new("502 Bad Gateway", error.to_string()))?;
                if size == 0 {
                    loop {
                        let trailer = read_chunk_line(&mut reader, &mut total).await?;
                        if !trailer.ends_with(b"\r\n") {
                            return Err(ProxyError::new(
                                "400 Bad Request",
                                "invalid chunk trailer line",
                            ));
                        }
                        upstream.write_all(&trailer).await.map_err(|error| {
                            ProxyError::new("502 Bad Gateway", error.to_string())
                        })?;
                        if trailer == b"\r\n" {
                            return Ok(());
                        }
                    }
                }
                copy_exact(&mut reader, upstream, size).await?;
                let mut terminator = [0u8; 2];
                reader.read_exact(&mut terminator).await.map_err(|error| {
                    ProxyError::new("400 Bad Request", format!("incomplete chunk: {error}"))
                })?;
                if terminator != *b"\r\n" {
                    return Err(ProxyError::new(
                        "400 Bad Request",
                        "invalid chunk terminator",
                    ));
                }
                upstream
                    .write_all(&terminator)
                    .await
                    .map_err(|error| ProxyError::new("502 Bad Gateway", error.to_string()))?;
                total = total.saturating_add(2);
            }
        }
    }
}

async fn copy_exact<R, W>(reader: &mut R, writer: &mut W, mut bytes: u64) -> Result<(), ProxyError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = [0u8; 16 * 1024];
    while bytes > 0 {
        let length = usize::try_from(bytes.min(buffer.len() as u64)).unwrap_or(buffer.len());
        let read = reader.read(&mut buffer[..length]).await.map_err(|error| {
            ProxyError::new("400 Bad Request", format!("reading request body: {error}"))
        })?;
        if read == 0 {
            return Err(ProxyError::new(
                "400 Bad Request",
                "incomplete request body",
            ));
        }
        writer
            .write_all(&buffer[..read])
            .await
            .map_err(|error| ProxyError::new("502 Bad Gateway", error.to_string()))?;
        bytes -= read as u64;
    }
    Ok(())
}

async fn read_chunk_line<R>(reader: &mut R, total: &mut usize) -> Result<Vec<u8>, ProxyError>
where
    R: AsyncBufRead + Unpin,
{
    let mut line = Vec::new();
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|error| ProxyError::new("400 Bad Request", error.to_string()))?;
        if available.is_empty() {
            return Err(ProxyError::new(
                "400 Bad Request",
                "incomplete chunked body",
            ));
        }
        let length = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |position| position + 1);
        if total.saturating_add(line.len()).saturating_add(length) > MAX_HEADER_BYTES {
            return Err(ProxyError::new(
                "400 Bad Request",
                "chunk framing exceeds 64 KiB",
            ));
        }
        line.extend_from_slice(&available[..length]);
        let finished = line.last() == Some(&b'\n');
        reader.consume(length);
        if finished {
            *total = total.saturating_add(line.len());
            return Ok(line);
        }
    }
}

#[cfg(test)]
fn blocked_address(
    address: IpAddr,
    interfaces: Option<&InterfaceSnapshot>,
    block_networks: &[ipnet::IpNet],
    check_host_networks: bool,
    allowlisted: bool,
) -> Option<&'static str> {
    classify_ip(
        address,
        interfaces,
        block_networks,
        check_host_networks,
        allowlisted,
    )
    .reason
}

async fn read_head(stream: &mut TcpStream) -> Result<Vec<u8>, ProxyError> {
    let mut request = Vec::with_capacity(1024);
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        if request.len() == MAX_HEADER_BYTES {
            return Err(ProxyError::new(
                "431 Request Header Fields Too Large",
                "request headers exceed 64 KiB",
            ));
        }
        let start = request.len();
        let end = (start + 4096).min(MAX_HEADER_BYTES);
        request.resize(end, 0);
        let read = stream
            .read(&mut request[start..end])
            .await
            .map_err(|error| ProxyError::new("400 Bad Request", error.to_string()))?;
        request.truncate(start + read);
        if read == 0 {
            return Err(ProxyError::new(
                "400 Bad Request",
                "connection closed before headers",
            ));
        }
    }
    Ok(request)
}

#[derive(Debug)]
struct RequestTarget {
    host: String,
    port: u16,
    scheme: String,
    path_query: String,
    connect: bool,
    websocket: bool,
}

impl RequestTarget {
    fn parse(method: &str, raw: &str) -> Result<Self, String> {
        if method.eq_ignore_ascii_case("CONNECT") {
            let url = url::Url::parse(&format!("https://{raw}/"))
                .map_err(|_| "invalid CONNECT target".to_string())?;
            return Ok(Self {
                host: normalized_host(url.host_str().ok_or("CONNECT target has no host")?),
                port: url
                    .port_or_known_default()
                    .ok_or("CONNECT target has no port")?,
                scheme: "https".to_string(),
                path_query: String::new(),
                connect: true,
                websocket: false,
            });
        }
        let url = url::Url::parse(raw)
            .map_err(|_| "request target must be an absolute URL".to_string())?;
        let websocket = matches!(url.scheme(), "ws" | "wss");
        let scheme = match url.scheme() {
            "http" | "ws" => "http",
            "https" | "wss" => "https",
            _ => return Err("only HTTP, HTTPS, and WebSocket requests are supported".to_string()),
        };
        let host = normalized_host(url.host_str().ok_or("request target has no host")?);
        let port = url
            .port_or_known_default()
            .ok_or("request target has no port")?;
        let mut path_query = url.path().to_string();
        if let Some(query) = url.query() {
            path_query.push('?');
            path_query.push_str(query);
        }
        Ok(Self {
            host,
            port,
            scheme: scheme.to_string(),
            path_query,
            connect: false,
            websocket,
        })
    }

    fn host_header(&self) -> String {
        let default = if self.scheme == "https" { 443 } else { 80 };
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

fn authority(address: IpAddr, port: u16) -> String {
    match address {
        IpAddr::V4(v4) => format!("{v4}:{port}"),
        IpAddr::V6(v6) => format!("[{v6}]:{port}"),
    }
}

fn forwarded_request(
    head: &str,
    first_end: usize,
    target: &RequestTarget,
    address: IpAddr,
    through_proxy: bool,
) -> Result<String, ProxyError> {
    let mut words = head[..first_end].split_whitespace();
    let method = words.next().unwrap_or_default();
    let _ = words.next();
    let version = words.next().unwrap_or("HTTP/1.1");
    let request_target = if through_proxy {
        format!(
            "{}://{}{}",
            target.scheme,
            authority(address, target.port),
            target.path_query
        )
    } else {
        target.path_query.clone().if_empty("/")
    };
    let mut forwarded = format!("{method} {request_target} {version}\r\n");
    let header_lines = head[first_end + 2..].split("\r\n");
    let mut upgrade = None;
    for line in header_lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| ProxyError::new("400 Bad Request", "malformed request header"))?;
        if name.eq_ignore_ascii_case("upgrade") {
            upgrade = Some(value.trim().to_string());
        }
        if name.eq_ignore_ascii_case("host")
            || name.eq_ignore_ascii_case("connection")
            || name.eq_ignore_ascii_case("proxy-connection")
            || name.eq_ignore_ascii_case("proxy-authorization")
            || name.eq_ignore_ascii_case("keep-alive")
            || name.to_ascii_lowercase().starts_with("proxy-")
        {
            continue;
        }
        forwarded.push_str(line);
        forwarded.push_str("\r\n");
    }
    forwarded.push_str("Host: ");
    forwarded.push_str(&target.host_header());
    forwarded.push_str("\r\n");
    let is_websocket = target.websocket
        || upgrade
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("websocket"));
    if is_websocket {
        if let Some(upgrade) = upgrade {
            forwarded.push_str("Connection: Upgrade\r\nUpgrade: ");
            forwarded.push_str(&upgrade);
            forwarded.push_str("\r\n");
        }
    } else {
        forwarded.push_str("Connection: close\r\n");
    }
    forwarded.push_str("\r\n");
    Ok(forwarded)
}

trait IfEmpty {
    fn if_empty(self, default: &str) -> Self;
}

impl IfEmpty for String {
    fn if_empty(self, default: &str) -> Self {
        if self.is_empty() {
            default.to_string()
        } else {
            self
        }
    }
}

fn bypass_matches(raw: Option<&str>, host: &str, port: u16) -> bool {
    let host = normalized_host(host);
    raw.into_iter()
        .flat_map(|list| list.split([';', ',']))
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .any(|entry| bypass_entry_matches(entry, &host, port))
}

fn bypass_entry_matches(raw: &str, host: &str, port: u16) -> bool {
    let entry = raw.to_ascii_lowercase();
    if entry == "*" {
        return true;
    }
    // Chromium uses this token to disable its implicit loopback bypass. The
    // filter has no implicit bypass, so it intentionally matches nothing.
    if entry == "<-loopback>" {
        return false;
    }
    if entry == "<local>" {
        return !host.contains('.') && host.parse::<IpAddr>().is_err();
    }

    if let Ok(network) = entry.parse::<ipnet::IpNet>() {
        return host
            .parse::<IpAddr>()
            .is_ok_and(|address| network.contains(&address));
    }

    let (pattern, pattern_port) = split_bypass_port(&entry);
    if pattern_port.is_some_and(|pattern_port| pattern_port != port) {
        return false;
    }
    let pattern = normalized_host(pattern);
    if let Some(suffix) = pattern.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    if let Some(suffix) = pattern.strip_prefix('.') {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    host == pattern
}

fn split_bypass_port(entry: &str) -> (&str, Option<u16>) {
    let (host, port) = if entry.starts_with('[') {
        let Some(index) = entry.rfind("]:") else {
            return (entry, None);
        };
        (&entry[..=index], &entry[index + 2..])
    } else if let Some((host, port)) = entry.rsplit_once(':') {
        (host, port)
    } else {
        return (entry, None);
    };
    match port.parse::<u16>() {
        Ok(port) => (host, Some(port)),
        Err(_) => (entry, None),
    }
}

async fn connect_upstream_request(
    proxy: &UpstreamProxy,
    target: &RequestTarget,
    address: IpAddr,
    resolver: &dyn Resolver,
) -> Result<ProxyStream, ProxyError> {
    let mut stream = connect_upstream(proxy, resolver).await?;
    if proxy.scheme == "socks5" || proxy.scheme == "socks4" {
        socks_connect(&mut *stream, proxy.scheme.as_str(), address, target.port).await?;
    }
    Ok(stream)
}

async fn connect_upstream_tunnel(
    proxy: &UpstreamProxy,
    address: IpAddr,
    port: u16,
    resolver: &dyn Resolver,
) -> Result<ProxyStream, ProxyError> {
    let mut stream = connect_upstream(proxy, resolver).await?;
    match proxy.scheme.as_str() {
        "http" | "https" => {
            let destination = authority(address, port);
            stream
                .write_all(format!("CONNECT {destination} HTTP/1.1\r\nHost: {destination}\r\nProxy-Connection: keep-alive\r\n\r\n").as_bytes())
                .await
                .map_err(|error| ProxyError::new("502 Bad Gateway", error.to_string()))?;
            let response = read_response_head(&mut *stream).await?;
            let status = response
                .split_whitespace()
                .nth(1)
                .and_then(|value| value.parse::<u16>().ok());
            if !status.is_some_and(|status| (200..300).contains(&status)) {
                return Err(ProxyError::new(
                    "502 Bad Gateway",
                    "upstream proxy refused CONNECT",
                ));
            }
        }
        "socks4" | "socks5" => {
            socks_connect(&mut *stream, proxy.scheme.as_str(), address, port).await?
        }
        _ => {
            return Err(ProxyError::new(
                "502 Bad Gateway",
                "unsupported upstream proxy",
            ));
        }
    }
    Ok(stream)
}

async fn connect_upstream(
    proxy: &UpstreamProxy,
    resolver: &dyn Resolver,
) -> Result<ProxyStream, ProxyError> {
    let addresses = resolver
        .resolve(&proxy.host, proxy.port)
        .await
        .map_err(|_| {
            ProxyError::new(
                "502 Bad Gateway",
                "upstream proxy name could not be resolved",
            )
        })?;
    let address = addresses
        .first()
        .ok_or_else(|| ProxyError::new("502 Bad Gateway", "upstream proxy has no addresses"))?;
    let stream = TcpStream::connect(SocketAddr::new(address.ip(), proxy.port))
        .await
        .map_err(|_| ProxyError::new("502 Bad Gateway", "upstream proxy connection failed"))?;
    if proxy.scheme != "https" {
        return Ok(Box::new(stream));
    }
    let native = rustls_native_certs::load_native_certs();
    let mut roots = RootCertStore::empty();
    let (added, _) = roots.add_parsable_certificates(native.certs);
    if added == 0 {
        return Err(ProxyError::new(
            "502 Bad Gateway",
            "no trust anchors for HTTPS proxy",
        ));
    }
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let server_name = ServerName::try_from(proxy.host.clone())
        .map_err(|_| ProxyError::new("502 Bad Gateway", "invalid HTTPS proxy name"))?;
    connector
        .connect(server_name, stream)
        .await
        .map(|stream| Box::new(stream) as ProxyStream)
        .map_err(|_| ProxyError::new("502 Bad Gateway", "HTTPS proxy TLS failed"))
}

async fn socks_connect(
    stream: &mut dyn ProxyIo,
    scheme: &str,
    address: IpAddr,
    port: u16,
) -> Result<(), ProxyError> {
    match scheme {
        "socks5" => socks5_connect(stream, address, port).await,
        "socks4" => socks4_connect(stream, address, port).await,
        _ => Err(ProxyError::new(
            "502 Bad Gateway",
            "unsupported SOCKS proxy",
        )),
    }
}

async fn socks5_connect(
    stream: &mut dyn ProxyIo,
    address: IpAddr,
    port: u16,
) -> Result<(), ProxyError> {
    stream.write_all(&[5, 1, 0]).await.map_err(upstream_error)?;
    let mut response = [0u8; 2];
    stream
        .read_exact(&mut response)
        .await
        .map_err(upstream_error)?;
    if response != [5, 0] {
        return Err(ProxyError::new(
            "502 Bad Gateway",
            "SOCKS5 proxy rejected anonymous auth",
        ));
    }
    let mut request = vec![5, 1, 0];
    match address {
        IpAddr::V4(v4) => {
            request.push(1);
            request.extend_from_slice(&v4.octets());
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                request.push(1);
                request.extend_from_slice(&v4.octets());
            } else {
                request.push(4);
                request.extend_from_slice(&v6.octets());
            }
        }
    }
    request.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&request).await.map_err(upstream_error)?;
    let mut reply = [0u8; 4];
    stream
        .read_exact(&mut reply)
        .await
        .map_err(upstream_error)?;
    if reply[0] != 5 || reply[1] != 0 {
        return Err(ProxyError::new(
            "502 Bad Gateway",
            "SOCKS5 proxy refused destination",
        ));
    }
    let address_size = match reply[3] {
        1 => 4,
        4 => 16,
        3 => {
            let mut size = [0u8; 1];
            stream.read_exact(&mut size).await.map_err(upstream_error)?;
            size[0] as usize
        }
        _ => return Err(ProxyError::new("502 Bad Gateway", "invalid SOCKS5 reply")),
    };
    let mut tail = vec![0u8; address_size + 2];
    stream.read_exact(&mut tail).await.map_err(upstream_error)?;
    Ok(())
}

async fn socks4_connect(
    stream: &mut dyn ProxyIo,
    address: IpAddr,
    port: u16,
) -> Result<(), ProxyError> {
    let v4 = match address {
        IpAddr::V4(v4) => v4,
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .ok_or_else(|| ProxyError::new("502 Bad Gateway", "SOCKS4 cannot route IPv6"))?,
    };
    let mut request = vec![4, 1];
    request.extend_from_slice(&port.to_be_bytes());
    request.extend_from_slice(&v4.octets());
    request.push(0);
    stream.write_all(&request).await.map_err(upstream_error)?;
    let mut response = [0u8; 8];
    stream
        .read_exact(&mut response)
        .await
        .map_err(upstream_error)?;
    if response[1] != 90 {
        return Err(ProxyError::new(
            "502 Bad Gateway",
            "SOCKS4 proxy refused destination",
        ));
    }
    Ok(())
}

async fn read_response_head(stream: &mut dyn ProxyIo) -> Result<String, ProxyError> {
    let mut response = Vec::with_capacity(256);
    while !response.windows(4).any(|window| window == b"\r\n\r\n") {
        if response.len() >= 16 * 1024 {
            return Err(ProxyError::new(
                "502 Bad Gateway",
                "upstream proxy headers too large",
            ));
        }
        let mut chunk = [0u8; 512];
        let read = stream.read(&mut chunk).await.map_err(upstream_error)?;
        if read == 0 {
            return Err(ProxyError::new(
                "502 Bad Gateway",
                "upstream proxy closed CONNECT",
            ));
        }
        response.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8(response)
        .map_err(|_| ProxyError::new("502 Bad Gateway", "upstream proxy response is not UTF-8"))
}

fn upstream_error(error: io::Error) -> ProxyError {
    ProxyError::new("502 Bad Gateway", error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    struct TestResolver {
        addresses: Mutex<HashMap<String, Vec<SocketAddr>>>,
        sequences: Mutex<HashMap<String, VecDeque<Vec<SocketAddr>>>>,
        calls: Mutex<HashMap<String, usize>>,
    }

    impl TestResolver {
        fn new() -> Self {
            Self {
                addresses: Mutex::new(HashMap::new()),
                sequences: Mutex::new(HashMap::new()),
                calls: Mutex::new(HashMap::new()),
            }
        }

        fn set(&self, host: &str, addresses: Vec<SocketAddr>) {
            self.addresses
                .lock()
                .unwrap()
                .insert(host.to_string(), addresses);
        }

        fn sequence(&self, host: &str, answers: Vec<Vec<SocketAddr>>) {
            self.sequences
                .lock()
                .unwrap()
                .insert(host.to_string(), answers.into_iter().collect());
        }

        fn calls(&self, host: &str) -> usize {
            self.calls.lock().unwrap().get(host).copied().unwrap_or(0)
        }
    }

    #[async_trait]
    impl Resolver for TestResolver {
        async fn resolve(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
            *self
                .calls
                .lock()
                .unwrap()
                .entry(host.to_string())
                .or_default() += 1;
            if let Ok(address) = host.parse::<IpAddr>() {
                return Ok(vec![SocketAddr::new(address, port)]);
            }
            if let Some(answer) = self
                .sequences
                .lock()
                .unwrap()
                .get_mut(host)
                .and_then(VecDeque::pop_front)
            {
                return Ok(answer);
            }
            self.addresses
                .lock()
                .unwrap()
                .get(host)
                .cloned()
                .ok_or_else(|| format!("no test address for {host}"))
        }
    }

    struct QueueRouteLookup {
        answers: Mutex<VecDeque<Result<RouteDecision, String>>>,
        calls: AtomicUsize,
    }

    impl QueueRouteLookup {
        fn new(answers: Vec<Result<RouteDecision, String>>) -> Self {
            Self {
                answers: Mutex::new(answers.into()),
                calls: AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::Relaxed)
        }
    }

    #[async_trait]
    impl RouteLookup for QueueRouteLookup {
        async fn lookup(&self, _function_id: &str, _host: &str) -> Result<RouteDecision, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("no route answer".to_string()))
        }
    }

    struct SlowRouteLookup;

    #[async_trait]
    impl RouteLookup for SlowRouteLookup {
        async fn lookup(&self, _function_id: &str, _host: &str) -> Result<RouteDecision, String> {
            std::future::pending().await
        }
    }

    fn settings(
        allow_hosts: Vec<String>,
        allowed_proxies: Vec<String>,
        route_resolver: Option<&str>,
    ) -> FilterSettings {
        FilterSettings {
            block_host_networks: true,
            block_networks: Vec::new(),
            allow_host_networks: allow_hosts
                .iter()
                .map(|entry| parse_host_port(entry).unwrap())
                .collect(),
            allowed_proxies: allowed_proxies
                .iter()
                .map(|entry| normalize_proxy(entry).unwrap())
                .collect(),
            route_resolver: route_resolver.map(str::to_string),
        }
    }

    fn empty_interface_snapshot() -> InterfaceSnapshot {
        InterfaceSnapshot {
            addresses: HashSet::new(),
            connected_networks: Vec::new(),
        }
    }

    fn interface(address: &str, netmask: &str) -> InterfaceAddress {
        InterfaceAddress {
            address: address.parse().unwrap(),
            netmask: netmask.parse().unwrap(),
        }
    }

    async fn filter(
        settings: FilterSettings,
        upstream: Option<&str>,
        bypass: Option<&str>,
        route_lookup: Option<Arc<dyn RouteLookup>>,
        resolver: Arc<dyn Resolver>,
    ) -> Arc<NetworkFilter> {
        filter_with_ssrf(settings, upstream, bypass, route_lookup, resolver, None).await
    }

    async fn filter_with_ssrf(
        settings: FilterSettings,
        upstream: Option<&str>,
        bypass: Option<&str>,
        route_lookup: Option<Arc<dyn RouteLookup>>,
        resolver: Arc<dyn Resolver>,
        strict_ssrf: Option<crate::ssrf::SsrfPolicy>,
    ) -> Arc<NetworkFilter> {
        NetworkFilter::start(
            SettingsSource::Fixed(settings),
            upstream,
            bypass,
            strict_ssrf,
            route_lookup,
            resolver,
        )
        .await
        .unwrap()
    }

    async fn read_headers(stream: &mut TcpStream) -> Vec<u8> {
        let mut response = Vec::new();
        let mut chunk = [0u8; 1024];
        while !response.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut chunk).await.unwrap();
            assert_ne!(read, 0, "connection ended before headers");
            response.extend_from_slice(&chunk[..read]);
        }
        response
    }

    async fn proxy_get(filter: &NetworkFilter, target: &str) -> String {
        proxy_response(filter, target)
            .await
            .lines()
            .next()
            .unwrap()
            .to_string()
    }

    async fn proxy_response(filter: &NetworkFilter, target: &str) -> String {
        let mut client = TcpStream::connect(filter.address).await.unwrap();
        client
            .write_all(
                format!("GET {target} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut response = Vec::new();
        client.read_to_end(&mut response).await.unwrap();
        String::from_utf8(response).unwrap()
    }

    async fn local_response_server(
        response_status: &'static str,
    ) -> (SocketAddr, JoinHandle<String>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_head(&mut stream).await.unwrap();
            let text = String::from_utf8(request).unwrap();
            let body = "ok";
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 {response_status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            text
        });
        (address, task)
    }

    async fn local_redirect_server(
        location: impl Into<String>,
    ) -> (SocketAddr, JoinHandle<String>) {
        let location = location.into();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_head(&mut stream).await.unwrap();
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            String::from_utf8(request).unwrap()
        });
        (address, task)
    }

    #[test]
    fn chromium_bypass_rules_only_skip_the_upstream_proxy() {
        assert!(bypass_matches(
            Some("*.internal.example;10.0.0.0/8"),
            "api.internal.example",
            443
        ));
        assert!(bypass_matches(
            Some("*.internal.example;10.0.0.0/8"),
            "10.2.3.4",
            443
        ));
        assert!(bypass_matches(Some("fc00::/7"), "fc00::12", 443));
        assert!(bypass_matches(Some("printer:80"), "printer", 80));
        assert!(!bypass_matches(Some("printer:80"), "printer", 8080));
        assert!(bypass_matches(Some("<local>"), "printer", 80));
        assert!(!bypass_matches(Some("<-loopback>"), "127.0.0.1", 80));
    }

    #[test]
    fn address_classes_cover_host_private_and_public_targets() {
        assert_eq!(address_class("http://127.0.0.1:80"), AddressClass::Host);
        assert_eq!(address_class("http://0.0.0.0:80"), AddressClass::Host);
        assert_eq!(address_class("http://10.4.5.6"), AddressClass::Private);
        assert_eq!(address_class("http://172.16.0.1"), AddressClass::Private);
        assert_eq!(address_class("http://192.168.0.1"), AddressClass::Private);
        assert_eq!(address_class("http://100.64.0.1"), AddressClass::Private);
        assert_eq!(address_class("http://[fc00::1]"), AddressClass::Private);
        assert_eq!(
            address_class("http://[::ffff:a04:506]"),
            AddressClass::Private
        );
        assert_eq!(address_class("http://[::a04:506]"), AddressClass::Private);
        assert_eq!(
            address_class("http://[64:ff9b::a04:506]"),
            AddressClass::Private
        );
        assert_eq!(address_class("http://[fe80::1]"), AddressClass::Private);
        assert_eq!(address_class("http://device.local"), AddressClass::Private);
        assert_eq!(address_class("http://203.0.113.4"), AddressClass::Public);
        assert_eq!(address_class("not a url"), AddressClass::Unavailable);
        if let Some(address) = system_interface_snapshot()
            .unwrap()
            .addresses
            .into_iter()
            .find(|address| !address.is_loopback() && !address.is_unspecified())
        {
            let host = match address {
                IpAddr::V4(v4) => v4.to_string(),
                IpAddr::V6(v6) => format!("[{v6}]"),
            };
            assert_eq!(
                address_class(&format!("http://{host}:80")),
                AddressClass::Host
            );
        }
    }

    #[test]
    fn route_resolver_answers_reject_unknown_or_missing_fields() {
        for answer in [
            serde_json::json!({"via": "engine", "proxy": "http://proxy.example:3128"}),
            serde_json::json!({"via": "route", "route": "home"}),
            serde_json::json!({"via": "route", "proxy": "http://proxy.example:3128"}),
            serde_json::json!({"via": "refused", "route": "blocked"}),
            serde_json::json!({"via": "unknown"}),
        ] {
            assert!(
                decode_route_decision(answer.clone()).is_err(),
                "unexpectedly accepted {answer}"
            );
        }
    }

    #[tokio::test]
    async fn proxy_binds_only_to_loopback() {
        let filter = filter(
            settings(Vec::new(), Vec::new(), None),
            None,
            None,
            None,
            Arc::new(TestResolver::new()),
        )
        .await;
        assert!(filter.address.ip().is_loopback(), "{}", filter.address);
    }

    #[tokio::test]
    async fn direct_dial_tries_each_checked_address_in_resolver_order() {
        let (origin, origin_request) = local_response_server("200 OK").await;
        let resolver = Arc::new(TestResolver::new());
        resolver.set(
            "fallback.test",
            vec![
                SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), origin.port()),
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), origin.port()),
            ],
        );
        let filter = filter(
            settings(
                vec![format!("fallback.test:{}", origin.port())],
                Vec::new(),
                None,
            ),
            None,
            None,
            None,
            resolver,
        )
        .await;

        let response = proxy_get(
            &filter,
            &format!("http://fallback.test:{}/checked-fallback", origin.port()),
        )
        .await;
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(
            origin_request
                .await
                .unwrap()
                .starts_with("GET /checked-fallback HTTP/1.1\r\n")
        );
    }

    #[tokio::test]
    async fn direct_route_dns_rebinding_to_a_non_loopback_interface_is_refused() {
        let interfaces = system_interface_snapshot().unwrap();
        let host = interfaces
            .addresses
            .iter()
            .copied()
            .find(|address| !address.is_loopback() && !address.is_unspecified())
            .expect("a non-loopback interface address is available");
        let resolver = Arc::new(TestResolver::new());
        resolver.sequence(
            "direct-rebind.test",
            vec![
                vec![SocketAddr::new("203.0.113.9".parse().unwrap(), 80)],
                vec![SocketAddr::new(host, 80)],
            ],
        );
        let runtime = FilterRuntime {
            settings: SettingsSource::Fixed(settings(Vec::new(), Vec::new(), None)),
            upstream: None,
            bypass: None,
            strict_ssrf: None,
            route_lookup: None,
            routes: tokio::sync::Mutex::new(HashMap::new()),
            resolver,
            refusals: Arc::new(AtomicU64::new(0)),
        };
        let target = RequestTarget::parse("GET", "http://direct-rebind.test:80/").unwrap();
        let settings = runtime.settings();
        assert_eq!(
            resolve_target(&target, &runtime, &settings, false)
                .await
                .unwrap(),
            ["203.0.113.9".parse::<IpAddr>().unwrap()]
        );
        let error = resolve_target(&target, &runtime, &settings, false)
            .await
            .unwrap_err();
        assert_eq!(error.status, "403 Forbidden");
        assert!(error.reason.contains("blocked"), "{error:?}");
    }

    #[tokio::test]
    async fn refuses_loopback_unspecified_link_local_and_interface_addresses() {
        let resolver = Arc::new(TestResolver::new());
        resolver.set(
            "mixed.test",
            vec![
                SocketAddr::new("203.0.113.9".parse().unwrap(), 9),
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 9),
            ],
        );
        let filter = filter(
            settings(Vec::new(), Vec::new(), None),
            None,
            None,
            None,
            resolver,
        )
        .await;
        let mut targets = vec![
            "http://127.0.0.2:9/".to_string(),
            "http://0.0.0.0:9/".to_string(),
            "http://169.254.12.34:9/".to_string(),
            "http://[::1]:9/".to_string(),
            "http://[::]:9/".to_string(),
            "http://[fe80::1]:9/".to_string(),
        ];
        if let Some(address) = system_interface_snapshot()
            .unwrap()
            .addresses
            .into_iter()
            .find(|address| !address.is_loopback() && !address.is_unspecified())
        {
            let host = match address {
                IpAddr::V4(v4) => v4.to_string(),
                IpAddr::V6(v6) => format!("[{v6}]"),
            };
            targets.push(format!("http://{host}:9/"));
        }
        for target in &targets {
            let status = proxy_get(&filter, target).await;
            assert!(status.starts_with("HTTP/1.1 403"), "{status}");
        }
        let mixed = proxy_get(&filter, "http://mixed.test:9/").await;
        assert!(mixed.starts_with("HTTP/1.1 403"), "{mixed}");
        assert_eq!(filter.refusals() as usize, targets.len() + 1);
    }

    #[tokio::test]
    async fn refuses_private_ranges_and_all_embedded_ipv4_forms() {
        let filter = filter(
            settings(Vec::new(), Vec::new(), None),
            None,
            None,
            None,
            Arc::new(TestResolver::new()),
        )
        .await;
        let private_v4 = ["10.4.5.6", "172.16.5.6", "192.168.5.6", "100.64.5.6"];
        let mut targets = Vec::new();
        for address in private_v4 {
            let v4 = address.parse::<Ipv4Addr>().unwrap();
            let octets = v4.octets();
            let halves = format!(
                "{:x}:{:x}",
                u16::from_be_bytes([octets[0], octets[1]]),
                u16::from_be_bytes([octets[2], octets[3]])
            );
            targets.extend([
                format!("http://{address}:80/"),
                format!("http://[::ffff:{halves}]:80/"),
                format!("http://[::{halves}]:80/"),
                format!("http://[64:ff9b::{halves}]:80/"),
            ]);
        }
        targets.push("http://[fc00::1]:80/".to_string());

        for target in &targets {
            let response = proxy_response(&filter, target).await;
            assert!(response.starts_with("HTTP/1.1 403"), "{target}: {response}");
            assert!(
                response.contains("private network address is blocked"),
                "{target}: {response}"
            );
            assert!(
                !response.contains(target.trim_start_matches("http://")),
                "refusal exposed the destination: {response}"
            );
        }
        assert_eq!(filter.refusals() as usize, targets.len());
    }

    #[tokio::test]
    async fn a_redirect_from_an_allowed_origin_to_a_private_range_is_refused() {
        let (origin, origin_request) = local_redirect_server("http://10.4.5.6:80/redirected").await;
        let filter = filter(
            settings(
                vec![format!("127.0.0.1:{}", origin.port())],
                Vec::new(),
                None,
            ),
            None,
            None,
            None,
            Arc::new(TestResolver::new()),
        )
        .await;

        let response = proxy_response(&filter, &format!("http://{origin}/start")).await;
        assert!(response.starts_with("HTTP/1.1 302"), "{response}");
        assert!(
            response.contains("Location: http://10.4.5.6:80/redirected"),
            "{response}"
        );
        assert!(
            origin_request
                .await
                .unwrap()
                .starts_with("GET /start HTTP/1.1\r\n")
        );
        let redirected = proxy_get(&filter, "http://10.4.5.6:80/redirected").await;
        assert!(redirected.starts_with("HTTP/1.1 403"), "{redirected}");
        assert_eq!(filter.refusals(), 1);
    }

    #[test]
    fn wrapped_addresses_keep_existing_host_loopback_unspecified_and_link_local_blocks() {
        let host = Ipv4Addr::new(203, 0, 113, 77);
        let host_interfaces = InterfaceSnapshot {
            addresses: HashSet::from([IpAddr::V4(host)]),
            connected_networks: Vec::new(),
        };
        let cases = [
            ("::ffff:7f00:1", "loopback address is blocked"),
            ("::7f00:1", "loopback address is blocked"),
            ("64:ff9b::7f00:1", "loopback address is blocked"),
            ("::ffff:0:0", "unspecified address is blocked"),
            ("64:ff9b::0:0", "unspecified address is blocked"),
            ("::ffff:a9fe:102", "link-local address is blocked"),
            ("::a9fe:102", "link-local address is blocked"),
            ("64:ff9b::a9fe:102", "link-local address is blocked"),
            ("::ffff:cb00:714d", "host interface address is blocked"),
            ("::cb00:714d", "host interface address is blocked"),
            ("64:ff9b::cb00:714d", "host interface address is blocked"),
        ];
        for (address, expected) in cases {
            assert_eq!(
                blocked_address(
                    address.parse().unwrap(),
                    Some(&host_interfaces),
                    &[],
                    true,
                    false
                ),
                Some(expected),
                "{address}"
            );
        }
    }

    #[test]
    fn connected_prefixes_cover_interface_masks_without_blocking_the_world() {
        let table = [
            interface("2001:db8:1::1", "ffff:ffff:ffff:ffff::"),
            interface("2001:db8:ab01:1::1", "ffff:ffff:ffff:ff00::"),
            interface("203.0.113.10", "255.255.255.0"),
            interface(
                "2001:db8:ffff::10",
                "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
            ),
            interface("198.51.100.25", "255.255.255.255"),
            // Some route tables expose a default route as an all-zero mask;
            // it must not turn the interface into a world-wide block.
            interface("198.51.100.1", "0.0.0.0"),
        ];
        let interfaces = interface_snapshot_from(&table).unwrap();
        assert_eq!(interfaces.connected_networks.len(), 5);

        for address in [
            "2001:db8:1::beef",       // v6 /64
            "2001:db8:ab01:ff::beef", // v6 /56
            "203.0.113.200",          // public v4 /24
            "2001:db8:ffff::10",      // v6 /128 point-to-point address
            "198.51.100.25",          // v4 /32 point-to-point address
            "198.51.100.1",           // default-route interface's own address
        ] {
            let classification = classify_ip(
                address.parse().unwrap(),
                Some(&interfaces),
                &[],
                true,
                false,
            );
            assert!(
                matches!(
                    classification.class,
                    AddressClass::Host | AddressClass::Private
                ),
                "{address}: {classification:?}"
            );
        }
        for address in [
            "2001:db8:2::1",        // outside the v6 /64
            "2001:db8:ab01:100::1", // outside the v6 /56
            "203.0.112.9",          // outside the public v4 /24
            "2001:db8:ffff::11",    // beside the v6 /128
            "198.51.100.26",        // beside the v4 /32
            "192.0.2.1",            // not captured by the /0 route mask
        ] {
            assert_eq!(
                classify_ip(
                    address.parse().unwrap(),
                    Some(&interfaces),
                    &[],
                    true,
                    false,
                )
                .class,
                AddressClass::Public,
                "{address}"
            );
        }
    }

    #[test]
    fn additional_blocked_networks_apply_even_without_the_host_network_switch() {
        let none = empty_interface_snapshot();
        let block_networks = ["198.51.100.0/24".parse().unwrap()];
        assert_eq!(
            classify_ip(
                "198.51.100.99".parse().unwrap(),
                Some(&none),
                &block_networks,
                false,
                false,
            )
            .class,
            AddressClass::Private
        );
        assert_eq!(
            classify_ip(
                "203.0.113.99".parse().unwrap(),
                Some(&none),
                &block_networks,
                false,
                false,
            )
            .class,
            AddressClass::Public
        );
    }

    #[test]
    fn a_missing_interface_table_never_classifies_a_public_address_as_public() {
        assert_eq!(
            classify_ip("203.0.113.7".parse().unwrap(), None, &[], true, false).class,
            AddressClass::Unavailable
        );
        assert_eq!(
            classify_ip(IpAddr::V4(Ipv4Addr::LOCALHOST), None, &[], true, false,).class,
            AddressClass::Host
        );
    }

    #[test]
    fn protocol_assignment_and_local_nat64_ranges_are_refused_outright() {
        let none = empty_interface_snapshot();
        for address in ["192.0.0.0", "192.0.0.9", "192.0.0.255"] {
            assert_eq!(
                blocked_address(address.parse().unwrap(), Some(&none), &[], false, true,),
                Some("protocol-assignment address is blocked"),
                "{address}"
            );
        }
        for address in ["64:ff9b:1::", "64:ff9b:1::1", "64:ff9b:1:ffff:ffff::1"] {
            assert_eq!(
                blocked_address(address.parse().unwrap(), Some(&none), &[], false, true,),
                Some("local-use NAT64 address is blocked"),
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn allowlisted_loopback_is_never_sent_to_an_upstream_proxy() {
        let (route_proxy_address, route_proxy_request) = local_response_server("200 OK").await;
        let route_proxy = format!("http://{route_proxy_address}");
        let lookup = Arc::new(QueueRouteLookup::new(vec![Ok(RouteDecision::Route {
            _route: "private-network".to_string(),
            proxy: route_proxy.clone(),
        })]));
        let resolver = Arc::new(TestResolver::new());
        let route_filter = filter(
            settings(
                vec!["127.0.0.1:80".to_string()],
                vec![route_proxy],
                Some("route::resolve"),
            ),
            None,
            None,
            Some(lookup),
            resolver,
        )
        .await;

        let status = proxy_get(&route_filter, "http://127.0.0.1:80/allowlisted-local").await;
        assert!(status.starts_with("HTTP/1.1 403"), "{status}");
        assert!(!route_proxy_request.is_finished(), "proxy was reached");
        route_proxy_request.abort();

        let (manual_proxy_address, manual_proxy_request) = local_response_server("200 OK").await;
        let manual_proxy = format!("http://{manual_proxy_address}");
        let manual = filter(
            settings(
                vec!["127.0.0.1:80".to_string()],
                vec![manual_proxy.clone()],
                None,
            ),
            Some(&manual_proxy),
            None,
            None,
            Arc::new(TestResolver::new()),
        )
        .await;
        let status = proxy_get(&manual, "http://127.0.0.1:80/allowlisted-local").await;
        assert!(status.starts_with("HTTP/1.1 403"), "{status}");
        assert!(!manual_proxy_request.is_finished(), "proxy was reached");
        manual_proxy_request.abort();
    }

    #[tokio::test]
    async fn scrapling_safe_mode_does_not_inherit_the_interactive_host_allowlist() {
        let filter = filter_with_ssrf(
            settings(vec!["127.0.0.1:9".to_string()], Vec::new(), None),
            None,
            None,
            None,
            Arc::new(TestResolver::new()),
            Some(crate::ssrf::SsrfPolicy {
                allow_loopback: false,
            }),
        )
        .await;

        let status = proxy_get(&filter, "http://127.0.0.1:9/safe-mode").await;
        assert!(status.starts_with("HTTP/1.1 403"), "{status}");
    }

    #[tokio::test]
    async fn dials_the_checked_address_and_preserves_the_host_header() {
        let (origin, response) = local_response_server("200 OK").await;
        let resolver = Arc::new(TestResolver::new());
        resolver.set("pin.test", vec![origin]);
        let filter = filter(
            settings(
                vec![format!("pin.test:{}", origin.port())],
                Vec::new(),
                None,
            ),
            None,
            None,
            None,
            resolver.clone(),
        )
        .await;
        let status = proxy_get(
            &filter,
            &format!("http://pin.test:{}/pinned?q=1", origin.port()),
        )
        .await;
        assert!(status.starts_with("HTTP/1.1 200"), "{status}");
        let request = response.await.unwrap();
        assert!(request.starts_with("GET /pinned?q=1 HTTP/1.1\r\n"));
        assert!(request.contains(&format!("\r\nHost: pin.test:{}\r\n", origin.port())));
        assert_eq!(resolver.calls("pin.test"), 1);
    }

    #[tokio::test]
    async fn a_public_dns_answer_that_rebinds_to_loopback_is_refused() {
        let (proxy_address, upstream_request) = local_response_server("200 OK").await;
        let resolver = Arc::new(TestResolver::new());
        resolver.sequence(
            "rebind.test",
            vec![
                vec![SocketAddr::new("203.0.113.9".parse().unwrap(), 80)],
                vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 80)],
            ],
        );
        let upstream = format!("http://{proxy_address}");
        let filter = filter(
            settings(Vec::new(), Vec::new(), None),
            Some(&upstream),
            None,
            None,
            resolver.clone(),
        )
        .await;
        let first = proxy_get(&filter, "http://rebind.test/first").await;
        assert!(first.starts_with("HTTP/1.1 200"), "{first}");
        let sent = upstream_request.await.unwrap();
        assert!(sent.starts_with("GET http://203.0.113.9:80/first HTTP/1.1\r\n"));
        let second = proxy_get(&filter, "http://rebind.test/second").await;
        assert!(second.starts_with("HTTP/1.1 403"), "{second}");
        assert_eq!(resolver.calls("rebind.test"), 2);
    }

    /// One address in every range the filter refuses, in every form that
    /// reaches it: each IPv4 range plain, IPv4-mapped, IPv4-compatible and
    /// NAT64, each IPv6 range plain, and this machine's own addresses in the
    /// same forms.
    fn protected_addresses() -> Vec<IpAddr> {
        let mut v4: Vec<Ipv4Addr> = [
            "10.4.5.6",
            "172.16.5.6",
            "192.168.5.6",
            "100.64.5.6",
            "127.0.0.2",
            "0.0.0.2",
            "169.254.1.2",
            "192.0.0.9",
        ]
        .iter()
        .map(|address| address.parse().unwrap())
        .collect();
        let mut v6: Vec<Ipv6Addr> = [
            "fc00::1",
            "fd7a:115c:a1e0::1",
            "::1",
            "fe80::1",
            "2002:a04:506::1",
            "2001:0:4136:e378:8000:63bf:f5fb:f9f9",
            "64:ff9b:1::1",
        ]
        .iter()
        .map(|address| address.parse().unwrap())
        .collect();
        // Every address this machine reports, loopback and link-local included.
        for own in system_interface_snapshot().unwrap().addresses {
            match own {
                IpAddr::V4(address) if !v4.contains(&address) => v4.push(address),
                IpAddr::V6(address) if !v6.contains(&address) => v6.push(address),
                _ => {}
            }
        }
        let mut addresses = Vec::new();
        for address in v4 {
            let [a, b, c, d] = address.octets();
            let nat64 = Ipv6Addr::from([0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0, a, b, c, d]);
            let compatible = Ipv6Addr::from([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, a, b, c, d]);
            addresses.extend([
                IpAddr::V4(address),
                IpAddr::V6(address.to_ipv6_mapped()),
                IpAddr::V6(compatible),
                IpAddr::V6(nat64),
            ]);
        }
        addresses.extend(v6.into_iter().map(IpAddr::V6));
        // A wrapped IPv4 form can equal a listed IPv6 one (`0.0.0.1` → `::1`).
        addresses.sort();
        addresses.dedup();
        addresses
    }

    #[test]
    fn the_protected_matrix_covers_every_range_and_form() {
        let addresses = protected_addresses();
        // 8 IPv4 ranges in 4 forms and 7 IPv6 addresses, before own addresses.
        assert!(addresses.len() >= 8 * 4 + 7, "{}", addresses.len());
        for address in &addresses {
            assert!(
                blocked_address(
                    *address,
                    Some(&system_interface_snapshot().unwrap()),
                    &[],
                    true,
                    false,
                )
                .is_some(),
                "{address} is in the matrix but not refused"
            );
        }
    }

    #[tokio::test]
    async fn a_direct_request_to_any_protected_address_is_refused() {
        for address in protected_addresses() {
            let filter = filter(
                settings(Vec::new(), Vec::new(), None),
                None,
                None,
                None,
                Arc::new(TestResolver::new()),
            )
            .await;
            let target = format!("http://{}:80/", url_host(address));
            let status = proxy_get(&filter, &target).await;
            assert!(status.starts_with("HTTP/1.1 403"), "{address}: {status}");
            assert_eq!(filter.refusals(), 1, "{address}");
        }
    }

    #[tokio::test]
    async fn outright_blocked_ranges_stay_blocked_when_the_host_filter_is_off() {
        for address in [
            "192.0.0.0",
            "192.0.0.9",
            "192.0.0.255",
            "64:ff9b:1::1",
            "64:ff9b:1:ffff:ffff::1",
        ] {
            let mut config = settings(Vec::new(), Vec::new(), None);
            config.block_host_networks = false;
            let filter = filter(config, None, None, None, Arc::new(TestResolver::new())).await;
            let target = format!("http://{}:80/", url_host(address.parse().unwrap()));
            let response = proxy_get(&filter, &target).await;
            assert!(
                response.starts_with("HTTP/1.1 403"),
                "{address}: {response}"
            );
            assert_eq!(filter.refusals(), 1, "{address}");
        }
    }

    #[tokio::test]
    async fn operator_blocked_networks_are_enforced_when_the_host_filter_is_off() {
        let mut config = settings(Vec::new(), Vec::new(), None);
        config.block_host_networks = false;
        config.block_networks = vec!["198.51.100.0/24".parse().unwrap()];
        let filter = filter(config, None, None, None, Arc::new(TestResolver::new())).await;
        let response = proxy_response(&filter, "http://198.51.100.9:80/").await;
        assert!(response.starts_with("HTTP/1.1 403"), "{response}");
        assert!(
            response.contains("operator-blocked network is blocked"),
            "{response}"
        );
        assert_eq!(filter.refusals(), 1);
    }

    fn url_host(address: IpAddr) -> String {
        match address {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        }
    }

    #[test]
    fn all_of_this_network_is_refused_not_only_its_first_address() {
        let none = empty_interface_snapshot();
        for address in [
            "0.0.0.0",
            "0.0.0.2",
            "0.255.255.255",
            "::2",
            "::ffff:0:2",
            "64:ff9b::2",
        ] {
            assert_eq!(
                blocked_address(address.parse().unwrap(), Some(&none), &[], true, false),
                Some("unspecified address is blocked"),
                "{address}"
            );
        }
        assert_eq!(
            blocked_address("1.0.0.1".parse().unwrap(), Some(&none), &[], true, false),
            None
        );
    }

    #[test]
    fn six_to_four_and_teredo_are_refused_but_neighbouring_global_ranges_are_not() {
        let none = empty_interface_snapshot();
        for address in ["2002::1", "2002:a04:506::1", "2001::1", "2001:0:ffff::1"] {
            assert_eq!(
                blocked_address(address.parse().unwrap(), Some(&none), &[], true, false),
                Some("IPv6 transition address is blocked"),
                "{address}"
            );
        }
        for address in ["2001:1::1", "2001:4860::8888", "2003::1", "2a00:1450::1"] {
            assert_eq!(
                blocked_address(address.parse().unwrap(), Some(&none), &[], true, false),
                None,
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn a_public_dns_answer_that_rebinds_into_any_protected_range_is_refused() {
        for (index, address) in protected_addresses().into_iter().enumerate() {
            let (proxy_address, upstream_request) = local_response_server("200 OK").await;
            let host = format!("rebind-{index}.test");
            let resolver = Arc::new(TestResolver::new());
            resolver.sequence(
                &host,
                vec![
                    vec![SocketAddr::new("203.0.113.9".parse().unwrap(), 80)],
                    vec![SocketAddr::new(address, 80)],
                ],
            );
            let upstream = format!("http://{proxy_address}");
            let filter = filter(
                settings(Vec::new(), Vec::new(), None),
                Some(&upstream),
                None,
                None,
                resolver.clone(),
            )
            .await;

            let first = proxy_get(&filter, &format!("http://{host}/first")).await;
            assert!(first.starts_with("HTTP/1.1 200"), "{address}: {first}");
            let sent = upstream_request.await.unwrap();
            assert!(sent.starts_with("GET http://203.0.113.9:80/first HTTP/1.1\r\n"));
            let second = proxy_get(&filter, &format!("http://{host}/second")).await;
            assert!(second.starts_with("HTTP/1.1 403"), "{address}: {second}");
            assert_eq!(resolver.calls(&host), 2, "{address}");
            assert_eq!(filter.refusals(), 1, "{address}");
        }
    }

    #[tokio::test]
    async fn a_redirect_into_any_protected_range_is_refused() {
        for address in protected_addresses() {
            let location = format!("http://{}:80/redirected", url_host(address));
            let (origin, origin_request) = local_redirect_server(location.clone()).await;
            let filter = filter(
                settings(
                    vec![format!("127.0.0.1:{}", origin.port())],
                    Vec::new(),
                    None,
                ),
                None,
                None,
                None,
                Arc::new(TestResolver::new()),
            )
            .await;

            let response = proxy_response(&filter, &format!("http://{origin}/start")).await;
            assert!(
                response.starts_with("HTTP/1.1 302"),
                "{address}: {response}"
            );
            assert!(
                response.contains(&format!("Location: {location}")),
                "{address}: {response}"
            );
            origin_request.await.unwrap();
            let redirected = proxy_get(&filter, &location).await;
            assert!(
                redirected.starts_with("HTTP/1.1 403"),
                "{address}: {redirected}"
            );
            assert_eq!(filter.refusals(), 1, "{address}");
        }
    }

    #[tokio::test]
    async fn host_exception_resolution_refuses_rebinding_and_limits_loopback() {
        let resolver = Arc::new(TestResolver::new());
        let host_address = system_interface_snapshot()
            .unwrap()
            .addresses
            .into_iter()
            .find(|address| !address.is_loopback() && !address.is_unspecified())
            .expect("a non-loopback interface address is available");
        resolver.set(
            "hub-rebind.test",
            vec![SocketAddr::new("203.0.113.9".parse().unwrap(), 443)],
        );
        resolver.set(
            "hub-interface.test",
            vec![SocketAddr::new(host_address, 443)],
        );
        resolver.set(
            "hub-mixed.test",
            vec![
                SocketAddr::new(host_address, 443),
                SocketAddr::new("203.0.113.10".parse().unwrap(), 443),
            ],
        );
        let filter = filter(
            settings(Vec::new(), Vec::new(), None),
            None,
            None,
            None,
            resolver,
        )
        .await;

        assert!(
            filter
                .resolve_hub_address("hub-rebind.test", 443, false)
                .await
                .is_err()
        );
        assert_eq!(
            filter
                .resolve_hub_address("hub-interface.test", 443, false)
                .await
                .unwrap(),
            host_address
        );
        assert!(
            filter
                .resolve_hub_address("hub-mixed.test", 443, false)
                .await
                .is_err(),
            "one non-interface answer must refuse the mixed DNS result"
        );
        assert!(
            filter
                .resolve_hub_address("127.0.0.1", 443, false)
                .await
                .is_err()
        );
        assert_eq!(
            filter
                .resolve_hub_address("127.0.0.1", 443, true)
                .await
                .unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert_eq!(
            filter.resolve_hub_address("::1", 443, true).await.unwrap(),
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        );

        let blocked_resolver = Arc::new(TestResolver::new());
        blocked_resolver.set(
            "hub-blocked.test",
            vec![
                SocketAddr::new(host_address, 443),
                SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 443),
            ],
        );
        let mut blocked_settings = settings(Vec::new(), Vec::new(), None);
        blocked_settings.block_networks = vec!["::1/128".parse().unwrap()];
        let blocked_filter =
            self::filter(blocked_settings, None, None, None, blocked_resolver).await;
        assert!(
            blocked_filter
                .resolve_hub_address("hub-blocked.test", 443, true)
                .await
                .is_err(),
            "a blocked answer must refuse the whole hub DNS result, even when another answer is local"
        );
    }

    #[test]
    fn hub_exceptions_refuse_fixed_ranges_even_when_assigned_to_an_interface() {
        let reserved_v4 = IpAddr::V4("192.0.0.9".parse().unwrap());
        let reserved_nat64 = IpAddr::V6("64:ff9b:1::9".parse().unwrap());
        let ordinary_interface = IpAddr::V4("198.51.100.9".parse().unwrap());
        let interfaces = InterfaceSnapshot {
            addresses: HashSet::from([reserved_v4, reserved_nat64, ordinary_interface]),
            connected_networks: Vec::new(),
        };

        for address in [
            "192.0.0.9",
            "64:ff9b:1::9",
            "::ffff:192.0.0.9",
            "::192.0.0.9",
            "64:ff9b::192.0.0.9",
        ] {
            assert!(
                !NetworkFilter::hub_address_allowed(
                    address.parse().unwrap(),
                    &interfaces,
                    &[],
                    false,
                ),
                "hub exception accepted fixed-range address {address}"
            );
        }

        assert!(NetworkFilter::hub_address_allowed(
            ordinary_interface,
            &interfaces,
            &[],
            false,
        ));
        assert!(!NetworkFilter::hub_address_allowed(
            IpAddr::V4("198.51.100.10".parse().unwrap()),
            &interfaces,
            &[],
            false,
        ));
    }

    #[tokio::test]
    async fn route_resolver_supports_engine_route_and_refused() {
        let proxy = "socks5://relay.example:1080";
        let lookup = Arc::new(QueueRouteLookup::new(vec![
            Ok(RouteDecision::Engine),
            Ok(RouteDecision::Route {
                _route: "home".to_string(),
                proxy: proxy.to_string(),
            }),
            Ok(RouteDecision::Refused {
                _route: "blocked".to_string(),
                reason: "route is unavailable".to_string(),
            }),
            Ok(RouteDecision::Route {
                _route: "unlisted".to_string(),
                proxy: "http://other.example:3128".to_string(),
            }),
        ]));
        let runtime = FilterRuntime {
            settings: SettingsSource::Fixed(settings(
                Vec::new(),
                vec![proxy.to_string()],
                Some("route::resolve"),
            )),
            upstream: None,
            bypass: None,
            strict_ssrf: None,
            route_lookup: Some(lookup.clone()),
            routes: tokio::sync::Mutex::new(HashMap::new()),
            resolver: Arc::new(TestResolver::new()),
            refusals: Arc::new(AtomicU64::new(0)),
        };
        assert!(
            runtime
                .route_for("engine.test")
                .await
                .unwrap()
                .upstream
                .is_none()
        );
        assert_eq!(
            runtime
                .route_for("route.test")
                .await
                .unwrap()
                .upstream
                .unwrap()
                .scheme,
            "socks5"
        );
        let error = runtime.route_for("refused.test").await.unwrap_err();
        assert_eq!(error.status, "403 Forbidden");
        assert!(error.reason.contains("route is unavailable"));
        let error = runtime.route_for("unlisted.test").await.unwrap_err();
        assert_eq!(error.status, "403 Forbidden");
        assert!(error.reason.contains("`allowed_proxies`"));
        assert_eq!(lookup.calls(), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn route_resolver_errors_and_timeouts_fail_closed() {
        let error_lookup = Arc::new(QueueRouteLookup::new(vec![Err("failed".to_string())]));
        let error_runtime = FilterRuntime {
            settings: SettingsSource::Fixed(settings(
                Vec::new(),
                Vec::new(),
                Some("route::resolve"),
            )),
            upstream: None,
            bypass: None,
            strict_ssrf: None,
            route_lookup: Some(error_lookup),
            routes: tokio::sync::Mutex::new(HashMap::new()),
            resolver: Arc::new(TestResolver::new()),
            refusals: Arc::new(AtomicU64::new(0)),
        };
        assert!(error_runtime.route_for("error.test").await.is_err());

        let timeout_runtime = FilterRuntime {
            settings: SettingsSource::Fixed(settings(
                Vec::new(),
                Vec::new(),
                Some("route::resolve"),
            )),
            upstream: None,
            bypass: None,
            strict_ssrf: None,
            route_lookup: Some(Arc::new(SlowRouteLookup)),
            routes: tokio::sync::Mutex::new(HashMap::new()),
            resolver: Arc::new(TestResolver::new()),
            refusals: Arc::new(AtomicU64::new(0)),
        };
        let error = timeout_runtime.route_for("timeout.test").await.unwrap_err();
        assert_eq!(error.status, "403 Forbidden");
        assert!(error.reason.contains("timed out"));
    }

    #[tokio::test(start_paused = true)]
    async fn route_cache_expires_after_five_seconds() {
        let lookup = Arc::new(QueueRouteLookup::new(vec![
            Ok(RouteDecision::Engine),
            Ok(RouteDecision::Engine),
        ]));
        let runtime = FilterRuntime {
            settings: SettingsSource::Fixed(settings(
                Vec::new(),
                Vec::new(),
                Some("route::resolve"),
            )),
            upstream: None,
            bypass: None,
            strict_ssrf: None,
            route_lookup: Some(lookup.clone()),
            routes: tokio::sync::Mutex::new(HashMap::new()),
            resolver: Arc::new(TestResolver::new()),
            refusals: Arc::new(AtomicU64::new(0)),
        };
        runtime.route_for("cached.test").await.unwrap();
        runtime.route_for("cached.test").await.unwrap();
        assert_eq!(lookup.calls(), 1);
        tokio::time::advance(ROUTE_CACHE_TTL + Duration::from_millis(1)).await;
        runtime.route_for("fresh.test").await.unwrap();
        assert_eq!(lookup.calls(), 2);
        let routes = runtime.routes.lock().await;
        assert_eq!(routes.len(), 1);
        assert!(routes.contains_key("route::resolve\0fresh.test"));
    }

    #[tokio::test]
    async fn failed_route_proxy_is_dropped_without_direct_fallback() {
        let dead = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let dead_proxy_port = dead.local_addr().unwrap().port();
        drop(dead);
        let (origin, response) = local_response_server("200 OK").await;
        let proxy = format!("http://127.0.0.1:{dead_proxy_port}");
        let lookup = Arc::new(QueueRouteLookup::new(vec![
            Ok(RouteDecision::Route {
                _route: "home".to_string(),
                proxy: proxy.clone(),
            }),
            Ok(RouteDecision::Engine),
        ]));
        let resolver = Arc::new(TestResolver::new());
        resolver.sequence(
            "route-failure.test",
            vec![
                vec![SocketAddr::new(
                    "203.0.113.10".parse().unwrap(),
                    origin.port(),
                )],
                vec![origin],
            ],
        );
        let filter = filter(
            settings(
                vec![format!("route-failure.test:{}", origin.port())],
                vec![proxy],
                Some("route::resolve"),
            ),
            None,
            None,
            Some(lookup.clone()),
            resolver,
        )
        .await;
        let target = format!("http://route-failure.test:{}/first", origin.port());
        let first = proxy_get(&filter, &target).await;
        assert!(first.starts_with("HTTP/1.1 502"), "{first}");
        assert_eq!(lookup.calls(), 1);
        let second = proxy_get(&filter, &target).await;
        assert!(second.starts_with("HTTP/1.1 200"), "{second}");
        assert_eq!(lookup.calls(), 2);
        let origin_request = response.await.unwrap();
        assert!(origin_request.starts_with("GET /first HTTP/1.1\r\n"));
    }

    #[tokio::test]
    async fn manual_and_resolved_proxy_paths_chain_and_still_refuse_loopback() {
        let (manual_proxy_address, manual_proxy_request) = local_response_server("200 OK").await;
        let (route_proxy_address, route_proxy_request) = local_response_server("200 OK").await;
        let manual_proxy = format!("http://{manual_proxy_address}");
        let route_proxy = format!("http://{route_proxy_address}");
        let lookup = Arc::new(QueueRouteLookup::new(vec![Ok(RouteDecision::Route {
            _route: "home".to_string(),
            proxy: route_proxy.clone(),
        })]));
        let resolver = Arc::new(TestResolver::new());
        resolver.set(
            "per-tab.test",
            vec![SocketAddr::new("203.0.113.10".parse().unwrap(), 80)],
        );
        resolver.set(
            "routed.test",
            vec![SocketAddr::new("203.0.113.11".parse().unwrap(), 80)],
        );
        let manual = filter(
            settings(
                Vec::new(),
                vec![manual_proxy.clone(), route_proxy.clone()],
                Some("route::resolve"),
            ),
            Some(&manual_proxy),
            None,
            Some(lookup.clone()),
            resolver.clone(),
        )
        .await;
        let dynamic = filter(
            settings(
                Vec::new(),
                vec![manual_proxy, route_proxy],
                Some("route::resolve"),
            ),
            None,
            None,
            Some(lookup.clone()),
            resolver,
        )
        .await;
        let manual_status = proxy_get(&manual, "http://per-tab.test/path").await;
        assert!(manual_status.starts_with("HTTP/1.1 200"), "{manual_status}");
        let manual_request = manual_proxy_request.await.unwrap();
        assert!(
            manual_request.starts_with("GET http://203.0.113.10:80/path HTTP/1.1\r\n"),
            "{manual_request}"
        );

        let routed_status = proxy_get(&dynamic, "http://routed.test/path").await;
        assert!(routed_status.starts_with("HTTP/1.1 200"), "{routed_status}");
        let route_request = route_proxy_request.await.unwrap();
        assert!(
            route_request.starts_with("GET http://203.0.113.11:80/path HTTP/1.1\r\n"),
            "{route_request}"
        );
        assert_eq!(lookup.calls(), 1, "manual tab skips the route resolver");

        let loopback = "http://127.0.0.1:9/";
        let manual_status = proxy_get(&manual, loopback).await;
        let routed_status = proxy_get(&dynamic, loopback).await;
        assert!(manual_status.starts_with("HTTP/1.1 403"), "{manual_status}");
        assert!(routed_status.starts_with("HTTP/1.1 403"), "{routed_status}");
        assert_eq!(
            lookup.calls(),
            1,
            "protected hosts are blocked before route lookup"
        );
    }

    #[tokio::test]
    async fn a_plain_http_connection_carries_only_its_checked_request() {
        let origin = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let origin_address = origin.local_addr().unwrap();
        let (request_seen_sender, request_seen_receiver) = tokio::sync::oneshot::channel();
        let (response_sender, response_receiver) = tokio::sync::oneshot::channel();
        let origin_task = tokio::spawn(async move {
            let (mut stream, _) = origin.accept().await.unwrap();
            let first = read_head(&mut stream).await.unwrap();
            let split = first
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .unwrap()
                + 4;
            let mut body = first[split..].to_vec();
            if body.len() < 4 {
                let start = body.len();
                body.resize(4, 0);
                stream.read_exact(&mut body[start..]).await.unwrap();
            }
            body.truncate(4);
            let first = String::from_utf8(first[..split].to_vec()).unwrap();
            request_seen_sender.send(()).unwrap();
            response_receiver.await.unwrap();
            let mut next = [0u8; 1];
            let second_request_reached_origin =
                tokio::time::timeout(Duration::from_millis(100), stream.read(&mut next))
                    .await
                    .is_ok_and(|read| matches!(read, Ok(size) if size != 0));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            (first, body, second_request_reached_origin)
        });
        let filter = filter(
            settings(
                vec![format!("127.0.0.1:{}", origin_address.port())],
                Vec::new(),
                None,
            ),
            None,
            None,
            None,
            Arc::new(TestResolver::new()),
        )
        .await;
        let mut client = TcpStream::connect(filter.address).await.unwrap();
        client
            .write_all(
                format!(
                    "POST http://{origin_address}/first HTTP/1.1\r\nHost: {origin_address}\r\nContent-Length: 4\r\n\r\ndata"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        request_seen_receiver.await.unwrap();
        client
            .write_all(b"GET http://127.0.0.1:9/blocked HTTP/1.1\r\nHost: 127.0.0.1:9\r\n\r\n")
            .await
            .unwrap();
        response_sender.send(()).unwrap();
        let response = read_headers(&mut client).await;
        assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 200"));
        let mut tail = Vec::new();
        let _ = client.read_to_end(&mut tail).await;

        let (first_request, body, second_request_reached_origin) = origin_task.await.unwrap();
        assert!(
            first_request.starts_with("POST /first HTTP/1.1\r\n"),
            "{first_request}"
        );
        assert_eq!(body, b"data");
        assert!(
            first_request.contains("\r\nConnection: close\r\n"),
            "{first_request}"
        );
        assert!(
            !second_request_reached_origin,
            "an unchecked second request reached the first destination"
        );
    }

    #[tokio::test]
    async fn a_plain_http_proxy_can_reply_without_a_client_half_close() {
        let proxy_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let proxy_address = proxy_listener.local_addr().unwrap();
        let proxy_task = tokio::spawn(async move {
            let (mut stream, _) = proxy_listener.accept().await.unwrap();
            let request = read_head(&mut stream).await.unwrap();
            let mut extra = [0u8; 1];
            let half_closed =
                tokio::time::timeout(Duration::from_millis(100), stream.read(&mut extra))
                    .await
                    .is_ok_and(|read| matches!(read, Ok(0)));
            let response = if half_closed {
                b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .as_slice()
            } else {
                b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice()
            };
            stream.write_all(response).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        let proxy = format!("http://{proxy_address}");
        let resolver = Arc::new(TestResolver::new());
        resolver.set(
            "origin.test",
            vec![SocketAddr::new("203.0.113.9".parse().unwrap(), 80)],
        );
        let filter = filter(
            settings(Vec::new(), vec![proxy.clone()], None),
            Some(&proxy),
            None,
            None,
            resolver,
        )
        .await;

        let status = proxy_get(&filter, "http://origin.test/path").await;
        let request = proxy_task.await.unwrap();

        assert!(status.starts_with("HTTP/1.1 200"), "{status}");
        assert!(
            request.starts_with("GET http://203.0.113.9:80/path HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(request.contains("\r\nConnection: close\r\n"), "{request}");
    }
}
