//! Two explicit user actions, checking GitHub and installing a confirmed offer.
use crate::{
    catalog::{Check, Offer},
    download::Source,
    install::install_with_check,
};
use sb_contract::{
    services::{platform::PickOptions, Platform},
    AppError, Registry, Result, Shared, TaskContext,
};
use serde::Deserialize;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use ts_rs::TS;

struct Service {
    source: Box<dyn Source>,
    operation: Mutex<()>,
}

pub fn provide(shared: &Shared, source: impl Source + 'static) {
    shared.provide(Arc::new(Service { source: Box::new(source), operation: Mutex::new(()) }));
}

fn run<T>(cx: TaskContext, f: impl FnOnce(&dyn Source) -> Result<T>) -> Result<T> {
    let service = cx
        .shared()
        .service::<Service>()
        .ok_or_else(|| AppError::unsupported("Updates are available in the desktop application."))?;
    let _busy = service.operation.try_lock().map_err(|_| AppError::conflict("The updater is busy."))?;
    cx.check()?;
    f(service.source.as_ref())
}

fn check(cx: TaskContext, (): ()) -> Result<Check> {
    run(cx, |source| source.latest()?.check())
}

#[derive(Deserialize, TS)]
struct Request {
    offer: Offer,
    prompt: String,
}

fn download(cx: TaskContext, request: Request) -> Result<Option<String>> {
    run(cx.clone(), |source| {
        let platform = cx
            .shared()
            .service::<dyn Platform>()
            .ok_or_else(|| AppError::unsupported("No folder picker is available."))?;
        let options =
            PickOptions { title: Some(request.prompt), place: Some("smithbox-release".into()), ..Default::default() };
        let Some(parent) = platform.pick_folder(&options)? else { return Ok(None) };
        cx.check()?;
        let path = install_with_check(
            source,
            &request.offer,
            Path::new(&parent),
            |progress| cx.progress((progress * 10000.0) as usize, 10000),
            || cx.check(),
        )?;
        Ok(Some(path.display().to_string()))
    })
}

pub fn register(r: &mut Registry) {
    r.app_task("release/check", check);
    r.app_task("release/install", download);
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("sb-release/updater", register);
}
