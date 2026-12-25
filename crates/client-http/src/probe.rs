//! Tek adımın aşamalarını ölçer.
//!
//! Reqwest bu süreleri vermez. Bağlantı katmanı sarılır, DNS kendi çözümleyicimizden geçer;
//! TCP'nin bitip TLS'in başladığı an ise `hyper-util`'in "connected to" olayından okunur.
//! Bu olay bir gün kalkarsa TCP ve TLS birlikte `connect_ms` olarak görünür.

use std::fmt::{self, Write as _};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use client_core::console::HopTimings;
use http::{HeaderMap, StatusCode, Version};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tower_layer::Layer;
use tower_service::Service;
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing::span::{Attributes, Id, Record};
use tracing::{Dispatch, Event, Metadata, Subscriber};

/// Bir adımın ölçüm noktaları ve gerçekte giden, gelen header'ları.
pub struct HopProbe {
    started: Instant,
    marks: Mutex<Marks>,
}

#[derive(Default)]
struct Marks {
    sent: HeaderMap,
    response: Option<(StatusCode, Version, HeaderMap)>,
    connect_start: Option<Instant>,
    dns_start: Option<Instant>,
    dns_end: Option<Instant>,
    tcp_connected: Option<Instant>,
    connect_end: Option<Instant>,
    responded: Option<Instant>,
    downloaded: Option<Instant>,
}

impl Default for HopProbe {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            marks: Mutex::default(),
        }
    }
}

impl HopProbe {
    /// Motor, bağlantı katmanının ekledikleri dahil giden header'ları bildirir.
    pub fn sent(&self, headers: HeaderMap) {
        self.marks().sent = headers;
    }

    pub(crate) fn responded(&self, status: StatusCode, version: Version, headers: &HeaderMap) {
        let mut marks = self.marks();
        marks.responded = Some(Instant::now());
        marks.response = Some((status, version, headers.clone()));
    }

    pub(crate) fn downloaded(&self) {
        self.marks().downloaded = Some(Instant::now());
    }

    pub(crate) fn sent_headers(&self) -> HeaderMap {
        self.marks().sent.clone()
    }

    pub(crate) fn response(&self) -> Option<(StatusCode, Version, HeaderMap)> {
        self.marks().response.clone()
    }

    pub(crate) fn timings(&self) -> HopTimings {
        let marks = self.marks();
        let between = |from: Option<Instant>, to: Option<Instant>| Some(ms(to? - from?));
        // Bağlantı kurulurken havuzda boş bağlantı çıkarsa o kullanılır.
        let reused = marks.connect_end.is_none() && marks.responded.is_some();
        let tcp_start = marks.dns_end.or(marks.connect_start);
        let connected = if reused { None } else { marks.connect_end };
        let tcp_end = marks.tcp_connected.or(connected);
        HopTimings {
            reused,
            dns_ms: between(marks.dns_start, marks.dns_end).filter(|_| !reused),
            connect_ms: between(tcp_start, tcp_end).filter(|_| !reused),
            tls_ms: between(marks.tcp_connected, connected),
            wait_ms: between(connected.or(Some(self.started)), marks.responded),
            download_ms: between(marks.responded, marks.downloaded),
        }
    }

    fn mark(&self, set: impl FnOnce(&mut Marks, Instant)) {
        set(&mut self.marks(), Instant::now());
    }

    fn marks(&self) -> MutexGuard<'_, Marks> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn ms(duration: Duration) -> f64 {
    // Mikrosaniyeden ince ayrıntı gürültüdür.
    duration.as_micros() as f64 / 1000.0
}

tokio::task_local! {
    static PROBE: Arc<HopProbe>;
}

/// `work` sırasında kurulan bağlantıyı `probe`'a bağlar.
pub(crate) async fn in_probe<F: Future>(probe: Arc<HopProbe>, work: F) -> F::Output {
    PROBE.scope(probe, work).await
}

/// Sistem çözümleyicisi, süre ölçümüyle.
pub(crate) struct TimedResolver;

impl Resolve for TimedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let probe = PROBE.try_with(Arc::clone).ok();
        Box::pin(async move {
            if let Some(probe) = &probe {
                probe.mark(|marks, now| marks.dns_start = Some(now));
            }
            let addresses: Vec<_> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if let Some(probe) = &probe {
                probe.mark(|marks, now| marks.dns_end = Some(now));
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[derive(Clone)]
pub(crate) struct ConnectTimingLayer;

impl<S> Layer<S> for ConnectTimingLayer {
    type Service = TimedConnector<S>;

    fn layer(&self, inner: S) -> Self::Service {
        TimedConnector(inner)
    }
}

#[derive(Clone)]
pub(crate) struct TimedConnector<S>(S);

impl<S, R> Service<R> for TimedConnector<S>
where
    S: Service<R>,
    S::Future: Send + 'static,
    S::Response: Send,
    S::Error: Send,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, request: R) -> Self::Future {
        let connect = self.0.call(request);
        let Ok(probe) = PROBE.try_with(Arc::clone) else {
            return Box::pin(connect);
        };
        Box::pin(async move {
            probe.mark(|marks, now| marks.connect_start = Some(now));
            let events = Dispatch::new(ConnectEvents(probe.clone()));
            // Hyper bu işi arka plana alabilir; o zaman da aynı ölçüme yazsın.
            let result = PROBE
                .scope(probe.clone(), connect)
                .with_subscriber(events)
                .await;
            if result.is_ok() {
                probe.mark(|marks, now| marks.connect_end = Some(now));
            }
            result
        })
    }
}

/// Yalnızca tek bağlantının kurulumu boyunca etkin olan olay alıcısı.
struct ConnectEvents(Arc<HopProbe>);

impl Subscriber for ConnectEvents {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == "hyper_util::client::legacy::connect::http"
    }

    fn event(&self, event: &Event<'_>) {
        let mut message = Message(String::new());
        event.record(&mut message);
        if message.0.starts_with("connected to") {
            self.0.mark(|marks, now| marks.tcp_connected = Some(now));
        }
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        }
    }
}
