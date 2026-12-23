//! The HTTP side: one address, and the errors of the protocol in the form that the C# server gives them.

use std::convert::Infallible;
use std::time::Duration;

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderValue, CONTENT_TYPE};
use hyper::{Method, Request, Response, StatusCode};
use rmcp::model::{ErrorCode, ProtocolVersion};
use rmcp::transport::streamable_http_server::session::local::{LocalSessionManager, SessionConfig};
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::handler::Handler;

/// As Kestrel's, so that a client can send a picture.
const MAX_REQUEST: usize = 30_000_000;
/// As in the C# server.
const SESSION_IDLE: Duration = Duration::from_secs(2 * 60 * 60);

pub(super) type Body = BoxBody<Bytes, Infallible>;

/// Answers requests. Clones share the sessions.
#[derive(Clone)]
pub(super) struct Service(StreamableHttpService<Handler, LocalSessionManager>);

impl Service {
    /// `stop` ends the sessions.
    pub fn new(handler: Handler, stop: CancellationToken) -> Self {
        let mut sessions = LocalSessionManager::default();
        sessions.session_config = SessionConfig::default();
        sessions.session_config.keep_alive = Some(SESSION_IDLE);
        // The C# server sends no event before the answer, and some clients take the first one for it
        sessions.session_config.sse_retry = None;
        // A page in a browser can reach this computer, too, under its own name. So whoever asks has to be of here. `Host`
        // is checked by default
        let config = StreamableHttpServerConfig::default()
            .with_allowed_origins(
                ["http", "https"]
                    .iter()
                    .flat_map(|scheme| ["localhost", "127.0.0.1", "[::1]"].map(|host| format!("{scheme}://{host}:*"))),
            )
            .enforce_origin_validation()
            .with_max_request_body_bytes(MAX_REQUEST)
            .with_sse_retry(None)
            .with_cancellation_token(stop);
        Self(StreamableHttpService::new(move || Ok(handler.clone()), sessions.into(), config))
    }

    pub async fn answer(self, request: Request<Incoming>) -> Result<Response<Body>, Infallible> {
        let path = request.uri().path();
        if !path.strip_suffix('/').unwrap_or(path).eq_ignore_ascii_case("/mcp") {
            return Ok(empty(StatusCode::NOT_FOUND));
        }
        if ![Method::GET, Method::POST, Method::DELETE].contains(request.method()) {
            return Ok(empty(StatusCode::METHOD_NOT_ALLOWED));
        }
        let method = request.method().clone();
        let (parts, body) = request.into_parts();
        let body = match Limited::new(body, MAX_REQUEST).collect().await {
            Ok(body) => body.to_bytes(),
            Err(_) => return Ok(empty(StatusCode::PAYLOAD_TOO_LARGE)),
        };
        let response = self.0.handle(Request::from_parts(parts, Full::new(body.clone()))).await;
        Ok(match response.status() {
            status if status.is_success() => match response.headers().get(CONTENT_TYPE) {
                None if method == Method::DELETE => empty(StatusCode::OK),
                _ => response,
            },
            _ => with_json_error(response, &body).await,
        })
    }
}

fn empty(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(Full::default().boxed());
    *response.status_mut() = status;
    response
}

/// How rmcp says that it doesn't know a version. A client that does speak it tries another one then.
const UNKNOWN_VERSION: &str = "Unsupported MCP-Protocol-Version: ";

/// Errors before a request reaches the handler are only a text. Clients show the message of an error object.
async fn with_json_error(response: Response<Body>, request: &[u8]) -> Response<Body> {
    let (mut parts, body) = response.into_parts();
    let Ok(body) = body.collect().await;
    let body = body.to_bytes();
    if serde_json::from_slice::<Value>(&body).is_ok_and(|body| body.is_object()) {
        return Response::from_parts(parts, Full::new(body).boxed());
    }
    let text = String::from_utf8_lossy(&body);
    let mut data = None;
    let (code, message) = match parts.status {
        StatusCode::NOT_FOUND => (-32001, "Session not found".to_owned()),
        StatusCode::NOT_ACCEPTABLE => {
            (-32000, "Not Acceptable: Client must accept both application/json and text/event-stream".to_owned())
        }
        StatusCode::UNSUPPORTED_MEDIA_TYPE => return empty(parts.status),
        StatusCode::BAD_REQUEST if text.contains(UNKNOWN_VERSION) => {
            let requested = text.rsplit(' ').next().unwrap_or_default();
            let supported: Vec<_> = ProtocolVersion::KNOWN_VERSIONS.iter().map(ProtocolVersion::as_str).collect();
            data = Some(json!({ "supported": supported, "requested": requested }));
            (
                ErrorCode::UNSUPPORTED_PROTOCOL_VERSION.0,
                format!("Bad Request: The MCP-Protocol-Version header value '{requested}' is not supported."),
            )
        }
        StatusCode::BAD_REQUEST if text.starts_with("Bad Request") => (-32000, text.into_owned()),
        StatusCode::BAD_REQUEST => (-32000, format!("Bad Request: {text}")),
        _ => (-32000, text.into_owned()),
    };
    let request: Value = serde_json::from_slice(request).unwrap_or_default();
    let mut error = json!({ "error": { "code": code, "message": message }, "id": request["id"], "jsonrpc": "2.0" });
    if let Some(data) = data {
        error["error"]["data"] = data;
    }
    parts.headers.remove(hyper::header::CONTENT_LENGTH);
    parts.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Response::from_parts(parts, Full::new(Bytes::from(error.to_string())).boxed())
}
