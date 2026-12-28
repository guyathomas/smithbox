//! Loopback HTTP/2 only. The original Startup.json switch is respected,
//! but a first launch or an old C# config is not permission to serve data.
use super::{proto::internal::soapstone_server::SoapstoneServer, rpc::Service};
use sb_contract::{event::SettingsChanged, App, Event, Host, Result, Shared};
use sb_settings::Startup;
use serde::Serialize;
use std::{
    net::Ipv4Addr,
    sync::{Arc, Weak},
    thread,
    time::Duration,
};
use tokio::{net::TcpListener, sync::watch};
use tokio_stream::wrappers::TcpListenerStream;
use tokio_util::sync::CancellationToken;
use tonic::transport::Server;
use ts_rs::TS;

const PORT: u16 = 22720;

#[derive(Clone, Default, Serialize, TS)]
pub struct SoapstoneStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub error: Option<String>,
}

#[derive(Default, Clone)]
struct State {
    port: u16,
    error: Option<String>,
    running: bool,
    changes: Option<Arc<watch::Sender<()>>>,
}

pub(super) fn allowed(shared: &Shared) -> bool {
    let settings = shared.get::<Startup>();
    settings.System_Enable_Soapstone_Server && settings.System_Allow_Soapstone_Clients == Some(true)
}

pub(super) fn status(app: &App, (): ()) -> Result<SoapstoneStatus> {
    let state = app.shared.get::<State>();
    Ok(SoapstoneStatus {
        enabled: allowed(&app.shared),
        running: state.running,
        port: if state.port == 0 { PORT } else { state.port },
        error: state.error.clone(),
    })
}

pub(super) fn enable(app: &mut App, enabled: bool) -> Result<()> {
    app.shared.update(|startup: &mut Startup| {
        startup.System_Allow_Soapstone_Clients = Some(enabled);
        // Do not change a C# preference when the user disables this listener.
        if enabled {
            startup.System_Enable_Soapstone_Server = true;
        }
    });
    if let Some(changes) = &app.shared.get::<State>().changes {
        changes.send_replace(());
    }
    app.emit(Event::SettingsChanged(SettingsChanged { keys: vec!["System_Allow_Soapstone_Clients".into()] }));
    Ok(())
}

/// Called once after `sb_core::app_host::start`. No socket is bound until
/// the user opts in. Dropping the last host releases the listener too.
pub fn start(host: &Arc<Host>) {
    start_on(host, PORT);
}

fn report(host: &Weak<Host>, running: bool, error: Option<String>) {
    if let Some(host) = host.upgrade() {
        host.shared.update(|state: &mut State| {
            state.running = running;
            state.error = error;
        });
    }
}

/// Bind to a different loopback port for an embedded host, or port 0 for isolation.
pub fn start_on(host: &Arc<Host>, port: u16) {
    let (changes, rx) = watch::channel(());
    let first = host.shared.update(|state: &mut State| {
        if state.changes.is_some() {
            return false;
        }
        state.changes = Some(Arc::new(changes));
        state.port = port;
        true
    });
    if !first {
        return;
    }
    let weak = Arc::downgrade(host);
    let handle = weak.clone();
    let result =
        thread::Builder::new().name("Soapstone".into()).spawn(
            move || match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => {
                    runtime.block_on(run(handle, rx, port));
                    runtime.shutdown_background();
                }
                Err(error) => report(&handle, false, Some(error.to_string())),
            },
        );
    if let Err(error) = result {
        report(&weak, false, Some(error.to_string()))
    }
}

async fn run(host: Weak<Host>, mut rx: watch::Receiver<()>, port: u16) {
    loop {
        rx.borrow_and_update();
        let Some(enabled) = host.upgrade().map(|h| allowed(&h.shared)) else { return };
        if enabled {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
                Ok(listener) => {
                    let port = listener.local_addr().map_or(port, |a| a.port());
                    if let Some(h) = host.upgrade() {
                        h.shared.update(|s: &mut State| s.port = port);
                    }
                    report(&host, true, None);
                    if serve(host.clone(), &mut rx, listener).await {
                        continue;
                    }
                }
                Err(error) => report(&host, false, Some(error.to_string())),
            }
        } else {
            report(&host, false, None);
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

async fn serve(host: Weak<Host>, rx: &mut watch::Receiver<()>, listener: TcpListener) -> bool {
    let stopped = CancellationToken::new();
    let service = SoapstoneServer::new(Service::new(host.clone(), stopped.clone()));
    let server = Server::builder()
        .concurrency_limit_per_connection(8)
        .max_concurrent_streams(16)
        .timeout(Duration::from_secs(120));
    let serving = server.serve_with_incoming_shutdown(service, TcpListenerStream::new(listener), stopped.cancelled());
    tokio::pin!(serving);
    tokio::select! {
        _=rx.changed()=>{
            stopped.cancel();
            // A client with an idle connection must not delay turning the
            // service off or prevent binding a fresh listener.
            let _=tokio::time::timeout(Duration::from_secs(1),serving).await;
            report(&host,false,None);
            true
        }
        result=&mut serving=>{
            stopped.cancel();
            report(&host,false,result.err().map(|e|e.to_string()));
            false
        }
    }
}
