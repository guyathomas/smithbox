//! The commands of the page. One of them gives pictures too, for when the socket can't be reached: slower, but not blank.

use std::io;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;

use sb_contract::{App, AppError, Bytes, Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::protocol::FrameRequest;
use super::viewport::{Connection, FramePresenter};
use super::{SocketAddress, ViewportId, Viewports};

pub fn register(r: &mut Registry) {
    r.app_query("viewport/socket", socket);
    r.app_query("viewport/picture", picture);
}

fn socket(app: &App, (): ()) -> Result<SocketAddress> {
    let address = app.shared.get::<Viewports>().socket();
    address.map_err(|error| AppError::internal(format!("The viewport can't be reached: {error}")))
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct PictureArgs {
    pub viewport: ViewportId,
    /// A number that the page has made up, so that no other page is taken for it
    pub page: u32,
    /// The page has just begun to ask, so its counts start again
    pub first: bool,
    /// It had the viewport before. Then it doesn't take it from another page.
    pub again: bool,
    pub request: FrameRequest,
}

/// A page that asks for each picture
pub struct Asked {
    page: u32,
    connection: Connection,
    pictures: Receiver<Vec<u8>>,
}

/// Never waits: there are no more pictures in it than the page has asked for
struct Answers(Sender<Vec<u8>>);

impl FramePresenter for Answers {
    fn present(&self, header: &[u8], pixels: &[u8]) -> io::Result<()> {
        let picture = [header, pixels].concat();
        self.0.send(picture).map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn stop(&self) {}
}

/// A picture that is ready, or no bytes. It doesn't wait for one: queries hold a lock that others need.
fn picture(app: &App, args: PictureArgs) -> Result<Bytes> {
    let viewports = app.shared.get::<Viewports>();
    let gone = || AppError::not_found("The viewport is closed, or another page has it");
    let mut asked = viewports.asked.lock();
    if args.first {
        let viewport = viewports.get(args.viewport).ok_or_else(gone)?;
        let (send, pictures) = mpsc::channel();
        let answers = Arc::new(Answers(send));
        // An answer can get lost, and then the page still has the viewport
        let has_it = asked.get(&args.viewport).is_some_and(|asked| asked.page == args.page);
        let takes_it = !args.again || has_it;
        let connection = if takes_it { Some(viewport.connect(answers)) } else { viewport.reconnect(answers) };
        let connection = connection.ok_or_else(gone)?;
        asked.insert(args.viewport, Asked { page: args.page, connection, pictures });
    }
    let page = asked.get(&args.viewport).filter(|asked| asked.page == args.page).ok_or_else(gone)?;
    let is_connected = page.connection.request(args.request);
    match page.pictures.try_recv() {
        Ok(picture) => Ok(Bytes(picture)),
        Err(TryRecvError::Empty) if is_connected => Ok(Bytes(Vec::new())),
        Err(_) => {
            asked.remove(&args.viewport);
            Err(gone())
        }
    }
}
