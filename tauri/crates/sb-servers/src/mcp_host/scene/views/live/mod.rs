//! A capture can pause a live preview, including when no canvas is
//! connected. Always release that pause before the viewport lease.
mod actors;
mod animation;
mod behavior;
mod cutscene;
mod fx;
mod gparam;
mod lua;
mod tae;

use super::*;
pub(super) use actors::{render_facegen, render_projectile};
pub(super) use animation::render_animation;
pub(super) use behavior::render_behavior;
pub(super) use cutscene::render_cutscene;
pub(super) use fx::render_fx;
pub(super) use gparam::render_gparam;
pub(super) use lua::render_lua;
pub(super) use tae::render_time_act;

struct Restore<'a, T> {
    cx: &'a TaskContext,
    value: Option<T>,
    restore: fn(T, &Project) -> sb_contract::Result<()>,
}
impl<'a, T> Restore<'a, T> {
    fn new(cx: &'a TaskContext, value: T, restore: fn(T, &Project) -> sb_contract::Result<()>) -> Self {
        Self { cx, value: Some(value), restore }
    }
}
impl<T> std::ops::Deref for Restore<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value.as_ref().expect("held until drop")
    }
}
impl<T> Drop for Restore<'_, T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            let _ = self.cx.uncancellable().read(|p| (self.restore)(value, p));
        }
    }
}
