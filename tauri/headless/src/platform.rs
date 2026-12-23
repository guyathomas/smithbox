//! File dialogs and questions for tests in a browser: the test says beforehand what the user would answer.

use std::sync::Arc;

use sb_contract::services::platform::Platform;
use sb_contract::*;
use sb_core::app_host::testing::{PlatformAnswer, ScriptedPlatform};

pub fn register(r: &mut Registry) {
    r.app_task("test/answer-dialogs", |cx, answers: Vec<PlatformAnswer>| {
        let platform = scripted(&cx)?;
        answers.into_iter().for_each(|answer| platform.answer(answer));
        Ok(())
    });
    r.app_task("test/dialogs", |cx, (): ()| Ok(scripted(&cx)?.take_calls()));
}

pub fn provide(shared: &Shared) {
    let platform = Arc::new(ScriptedPlatform::default());
    shared.provide::<ScriptedPlatform>(platform.clone());
    shared.provide::<dyn Platform>(platform);
}

fn scripted(cx: &TaskContext) -> Result<Arc<ScriptedPlatform>> {
    cx.shared().service::<ScriptedPlatform>().ok_or_else(|| AppError::unsupported("This isn't available here"))
}
