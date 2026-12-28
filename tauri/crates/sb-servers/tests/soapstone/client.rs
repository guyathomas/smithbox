//! A separate HTTP/2 client. Use the exact public method path and wire
//! envelope, without calling server methods or adding a gRPC client to the app.
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::client::conn::http2;
use hyper_util::rt::{TokioExecutor, TokioIo};
use prost::Message;
use tokio::net::TcpStream;

pub(super) struct Client {
    port: u16,
    runtime: tokio::runtime::Runtime,
}

impl Client {
    pub fn new(port: u16) -> Self {
        Self { port, runtime: tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap() }
    }
    pub fn send(&self, method: &str, input: impl Message, origin: bool) -> (String, Bytes) {
        self.send_bytes(method, &input.encode_to_vec(), origin)
    }
    pub fn send_bytes(&self, method: &str, input: &[u8], origin: bool) -> (String, Bytes) {
        let port = self.port;
        self.runtime.block_on(async move {
            let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let (mut sender, connection) = http2::handshake(TokioExecutor::new(), TokioIo::new(stream)).await.unwrap();
            tokio::spawn(connection);
            let path = format!("http://127.0.0.1:{port}/SoapstoneLib.Proto.Internal.Soapstone/{method}");
            let mut r = hyper::Request::post(path).header("content-type", "application/grpc").header("te", "trailers");
            if origin {
                r = r.header("origin", "https://example.com")
            }
            let mut bytes = vec![0];
            bytes.extend_from_slice(&(input.len() as u32).to_be_bytes());
            bytes.extend_from_slice(input);
            let answer = sender.send_request(r.body(Full::new(Bytes::from(bytes))).unwrap()).await.unwrap();
            assert_eq!(answer.status().as_u16(), 200);
            let (head, body) = answer.into_parts();
            let full = body.collect().await.unwrap();
            let metadata = full.trailers().unwrap_or(&head.headers);
            let code = metadata["grpc-status"].to_str().unwrap().to_string();
            (code, full.to_bytes())
        })
    }

    pub fn call<R: Message + Default>(&self, method: &str, input: impl Message) -> R {
        let (code, answer) = self.send(method, input, false);
        assert_eq!(code, "0", "{method} returned status {code}");
        assert!(answer.len() >= 5);
        assert_eq!(answer[0], 0);
        let len = u32::from_be_bytes(answer[1..5].try_into().unwrap()) as usize;
        assert_eq!(len, answer.len() - 5);
        R::decode(&answer[5..]).unwrap()
    }
}
