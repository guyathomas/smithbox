use std::sync::Arc;

use sb_core::app_host::crash::guarded;

use super::delivery::Message;
use super::loaders::{AnyResource, LoadContext};
use super::manager::Shared;
use super::pool_state::Arrival;
use super::read::{Data, ToParse};
use super::{Kind, Pool};
use crate::textures::{Sizes, TextureResource};

/// Makes a resource of what was read. Whatever becomes of it, its ticket goes on or is dropped, and so is its share.
pub(super) fn parse(shared: &Arc<Shared>, ToParse { ticket, kind, source, data, compendium, share }: ToParse) {
    let job = &*ticket.job;
    if job.is_given_up() {
        return;
    }
    let pool = Pool::new(shared.clone(), job.pool.clone());
    let options = &job.options;
    let context =
        LoadContext { pool, source, access: options.access, connect_collision: options.connect_collision, compendium };
    let result = guarded(|| load(shared, kind, &data, &context));
    drop(data);
    let source = context.source;
    let what = || format!("{}: {} in {}", job.pool.name, source.entry, source.container);
    let resource = match result {
        Some(Ok(Some(resource))) => resource,
        Some(Ok(None)) => return tracing::debug!("{} is left out", what()),
        Some(Err(error)) => return tracing::error!("{} can't be loaded: {error}", what()),
        None => return tracing::error!("loading {} failed", what()),
    };
    if kind == Kind::Texture {
        // The card reads it from memory that wgpu holds until then
        shared.uploads.push(share);
    } else {
        drop(share);
    }
    let arrival = Arrival {
        kind,
        resource,
        source: Arc::new(source),
        access: options.access,
        job: job.number,
        is_reload: options.reload,
    };
    shared.deliveries.push(Message::Arrived(arrival, ticket));
}

/// `None` for textures that are left out on purpose
fn load(
    shared: &Shared,
    kind: Kind,
    data: &Data,
    context: &LoadContext,
) -> Result<Option<AnyResource>, Box<dyn std::error::Error + Send + Sync>> {
    match data {
        // Materials read textures in whole blocks, as the C# has them
        Data::Texture(texture) => match TextureResource::load(&shared.tables, texture, Sizes::WholeBlocks) {
            Ok(resource) => {
                if let Some(observe) = shared.consumption.get() {
                    observe(Kind::Texture, &texture.name, texture.bytes.len());
                }
                Ok(Some(Arc::new(resource)))
            }
            Err(error) if error.is_expected() => Ok(None),
            Err(error) => Err(error.into()),
        },
        Data::File(bytes) => match shared.loaders.get(kind) {
            Some(load) => load(bytes, context).map(Some),
            None => Ok(None),
        },
    }
}
