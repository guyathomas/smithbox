//! Check the project's saved PARAM definitions independently of the editor's
//! successful loads. Padding checks use the vanilla bank, including duplicate IDs.
use super::report::Report;
use ed_param::{
    bank::{ParamBanks, ParamDoc},
    edit_core::ParamViews,
    upgrader::Context,
};
use sb_containers::{decrypt_regulation, read_file_with, BinderFile, Bnd3, Bnd4};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_io::SoulsFile;
use sb_params::{parse_integer, Value};
use sb_project::{
    project_model::{containers_game, ProjectModel},
    vfs::{ProjectFiles, VfsPath},
};
use sb_settings::Localization;

pub(super) fn selected(banks: &ParamBanks, views: &ParamViews) -> Option<String> {
    let view = views.get(views.active()).ok()?;
    if view.stay().is_some() {
        return None;
    }
    let name = &banks.doc(view.param()?)?.name;
    Some(banks.vanilla.get(name)?.name.clone())
}

pub(super) fn padding(cx: &TaskContext, all: bool) -> Result<Report> {
    let params = cx.read(|p| {
        let banks = p.parts.get::<ParamBanks>()?;
        if all {
            return Ok(banks.vanilla.docs().cloned().collect::<Vec<_>>());
        }
        let doc = selected(banks, p.parts.get::<ParamViews>()?)
            .and_then(|name| banks.vanilla.get(&name))
            .ok_or_else(|| AppError::invalid("Select a param with a vanilla copy."))?;
        Ok(vec![doc.clone()])
    })?;
    let mut report = Report::default();
    for doc in &params {
        report.checking(cx, &doc.name, params.len())?;
        if let Err(error) = padding_in(cx, doc, &mut report) {
            cx.check()?;
            report.failed(&doc.name, error);
        }
    }
    Ok(report)
}

fn padding_in(cx: &TaskContext, doc: &ParamDoc, report: &mut Report) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let param = doc.param();
    let fields: Vec<_> = param
        .columns()
        .iter()
        .filter_map(|column| {
            let def = param.field(column)?;
            (def.internal_type == "dummy8").then_some((column, &def.internal_name))
        })
        .collect();
    for (i, row) in param.rows().iter().enumerate() {
        if i % 1024 == 0 {
            cx.check()?;
        }
        for &(column, name) in &fields {
            let nonzero = match param.value(i, column)? {
                Value::Bytes(bytes) => bytes.iter().any(|&n| n != 0),
                Value::U8(byte) => byte != 0,
                _ => false,
            };
            if nonzero {
                let message = words.format("DEV_Tool_Param_Validation_Non_Zero_Values", &[&doc.name, &row.id, name]);
                report.note(&doc.name, message);
                report.changed += 1;
            }
        }
    }
    Ok(())
}

fn paths(game: ProjectType) -> &'static [&'static str] {
    use ProjectType::*;
    match game {
        DES => &[
            "/param/gameparam/gameparamna.parambnd.dcx",
            "/param/gameparam/gameparamna.parambnd",
            "/param/gameparam/gameparam.parambnd.dcx",
            "/param/gameparam/gameparam.parambnd",
        ],
        DS1 => &["/param/GameParam/GameParam.parambnd", "/param/GameParam/GameParam.parambnd.dcx"],
        DS2 | DS2S => &["/enc_regulation.bnd.dcx"],
        DS3 => &["/Data0.bdt", "/param/gameparam/gameparam_dlc2.parambnd.dcx"],
        ER | AC6 | NR => &["/regulation.bin"],
        DB_NT => &["/param/gameparam/gameparam_nt.parambnd.dcx"],
        _ => &["/param/gameparam/gameparam.parambnd.dcx"],
    }
}

fn read_saved(files: &ProjectFiles, context: &Context) -> Result<(Vec<BinderFile>, u64)> {
    // Prefer an explicitly supplied regulation, as ParamValidator does. Also
    // support the normal name in each game, and an untouched game's binder.
    let game = context.game;
    let names = paths(game);
    let mut source = None;
    // The old DB writer used the network-test file name only in projects.
    let project_names = if game == ProjectType::DB {
        &["/param/gameparam/gameparam.parambnd.dcx", "/param/gameparam/gameparam_nt.parambnd.dcx"][..]
    } else {
        names
    };
    for (fs, paths) in
        [(files.project(), &["/regulation.bin"][..]), (files.project(), project_names), (files.vanilla(), names)]
    {
        for path in paths {
            if let Some(bytes) = fs.try_read(&VfsPath::new(path)?)? {
                source = Some(bytes);
                break;
            }
        }
        if source.is_some() {
            break;
        }
    }
    let bytes = source.ok_or_else(|| AppError::not_found("No PARAM binder found."))?;
    let (files, version) = if matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R) {
        let (binder, _) = read_file_with::<Bnd3>(&bytes, &context.options)?;
        (binder.files, binder.version)
    } else {
        let (binder, _) = if sb_containers::is_dcx(&bytes) || Bnd4::is(&bytes) {
            read_file_with::<Bnd4>(&bytes, &context.options)?
        } else {
            decrypt_regulation(&bytes, containers_game(game)?, &context.options)?
        };
        (binder.files, binder.version)
    };
    let version = parse_integer(&version)
        .map_err(|_| AppError::invalid(context.words.get("DEV_Tool_Regulation_Version_Failed")))?;
    Ok((files, version))
}

pub(super) fn validate(cx: &TaskContext) -> Result<Report> {
    let (context, files) = cx.read(|p| Ok((Context::of(p)?, p.parts.get::<ProjectModel>()?.files.clone())))?;
    let (files, version) = read_saved(&files, &context)?;
    let params: Vec<_> = files
        .iter()
        .filter_map(|file| {
            let filename = file.name.as_deref()?.rsplit(['\\', '/']).next()?;
            let (name, ext) = filename.rsplit_once('.')?;
            ext.eq_ignore_ascii_case("param").then_some((name, &file.bytes))
        })
        .collect();
    let mut report = Report::default();
    for &(name, data) in &params {
        report.checking(cx, name, params.len())?;
        if let Err(why) = context.read_param(name, data, version) {
            report.note(name, why);
        }
    }
    Ok(report)
}
