
// ---- the check with random projects

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Open2 {
    failed: bool,
    format_info: String,
    event_count: usize,
    generated_count: usize,
    fev_info: Option<String>,
    file_alias: Option<String>,
    status: String,
    in_project: bool,
    sounds: Vec<String>,
    events: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Round {
    ops: Vec<String>,
    count: usize,
    pending: Vec<String>,
    affected: Vec<String>,
    unsaved: BTreeMap<String, Open2>,
    ok: bool,
    saved: BTreeMap<String, String>,
    after: BTreeMap<String, Open2>,
    unreadable: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Find {
    number: i64,
    r#type: Option<i32>,
    found: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case2 {
    game: String,
    notes: Vec<String>,
    files: BTreeMap<String, String>,
    bank_count: usize,
    streamed_wem_count: usize,
    list: Vec<String>,
    opened: BTreeMap<String, Open2>,
    index_count: i64,
    index: BTreeMap<String, Vec<String>>,
    finds: Vec<Find>,
    rounds: Vec<Round>,
    reopened: Option<BTreeMap<String, Open2>>,
}

fn open2(world: &World, path: &str) -> Open2 {
    let id = world.bank(path);
    let Ok(loaded) = load_bank(&world.cx(), id) else { return Open2 { failed: true, ..Open2::default() } };
    let mut status = status(world, id, &loaded);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(30) {
        thread::sleep(Duration::from_millis(3));
        status = self::status(world, id, &loaded);
    }
    world.read(|project, sounds| {
        let texts = project.shared.get::<Localization>();
        let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
        let bank = sounds.find_bank(id).unwrap();
        let file = &sounds.files().banks[bank];
        let formats = loaded.formats.iter().map(|format| match format {
            BankFormat::Fmod { version, codec, encrypted: true } => format!("{version} {codec} (encrypted)"),
            BankFormat::Fmod { version, codec, encrypted: false } => format!("{version} {codec}"),
            BankFormat::Wwise { version } => format!("Wwise v{version}"),
        });
        let sound_lines = loaded.sounds.iter().enumerate().map(|(index, sound)| {
            let format = sounds.format_of(bank, sound);
            let source = sounds.source(bank, &loaded, index);
            let data = source.as_ref().map(|source| source.data.read().map_or_else(|_| "error".to_owned(), |data| digest(&data)));
            let is_not_audio = sound.place == Place::NotAudio;
            let mut played_by = sound.played_by.clone();
            played_by.sort_unstable();
            [
                index.to_string(),
                sound.media.to_string(),
                sound.display_name(),
                text(sound.source_file.as_ref()),
                type_and_id(sound.sound_id),
                text(sound.sound_id.and_then(|id| name_of_sound(aliases, id))),
                text(sound.inner_file.as_ref()),
                if is_not_audio { String::new() } else { format.codec },
                format.sample_rate.to_string(),
                format.channels.to_string(),
                (format.seconds.to_bits() as i64).to_string(),
                flag(format.is_approximate).to_owned(),
                sound.loop_start.map_or(-1, |at| at as i32).to_string(),
                sound.loop_end.map_or(-1, |at| at as i32).to_string(),
                flag(sound.is_streamed()).to_owned(),
                text(sound.stream_path().map(|path| path.as_str())),
                sound.object_count.to_string(),
                flag(is_not_audio).to_owned(),
                flag(sound.can_play()).to_owned(),
                text(source.as_ref().map(|source| &source.name)),
                text(source.as_ref().map(|source| source.extension)),
                source.as_ref().map_or(0, |source| source.number).to_string(),
                text(data),
                numbers(&played_by),
            ]
            .join("|")
        });
        let sound_lines = sound_lines.collect();
        let event_lines = loaded.events.iter().enumerate().map(|(index, event)| {
            let source = match event.name_source {
                NameSource::Unknown => "None",
                NameSource::List => "Table",
                NameSource::Rule => "Rule",
                NameSource::Guess => "Guess",
                NameSource::Project => "Fev",
            };
            let (counts, layers) = match &event.kind {
                EventKind::Wwise { play, stop, other } => {
                    (format!("{play}|{stop}|{other}|{}|False", event.external), "0|False|".to_owned())
                }
                EventKind::Fmod { layers, is_unread, sound_defs } => (
                    format!("1|0|0|{}|True", event.external),
                    format!("{layers}|{}|{}", flag(*is_unread), sound_defs.join(",")),
                ),
            };
            let alias = text(event.sound_id.and_then(|id| name_of_sound(aliases, id)));
            let (id, name) = (event.id, event.display_name());
            let sound = type_and_id(event.sound_id);
            format!("{index}|{id}|{name}|{source}|{sound}|{alias}|{counts}|{layers}|{}", numbers(&event.sounds))
        });
        let notes = loaded.projects.iter().map(|found| note(found, &texts)).collect::<Vec<_>>().join("; ");
        Open2 {
            failed: false,
            format_info: formats.collect::<Vec<_>>().join(", "),
            event_count: loaded.event_count,
            generated_count: loaded.generated_count,
            fev_info: Some(notes).filter(|notes| !notes.is_empty()),
            file_alias: Some(name_of_bank(aliases, &file.name).unwrap_or_default().to_owned()),
            status: status.clone(),
            in_project: sounds.files().is_in_project(&file.path),
            sounds: sound_lines,
            events: event_lines.collect(),
        }
    })
}

struct Report(String, Vec<String>, usize);

impl Report {
    fn same<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, found: T, expected: T) {
        self.2 += 1;
        if found != expected {
            self.1.push(format!("{}: {what}\n    C#   {expected:?}\n    Rust {found:?}", self.0));
        }
    }

    fn banks(&mut self, expected: &BTreeMap<String, Open2>, world: &World, when: &str) {
        for (path, expected) in expected {
            let mut found = open2(world, path);
            let mut expected = expected.clone();
            for one in [&mut found, &mut expected] {
                one.file_alias = Some(one.file_alias.clone().unwrap_or_default());
                if one.failed {
                    *one = Open2 { failed: true, ..Open2::default() };
                }
                one.status = one.status.trim().to_owned();
                if when.contains("unsaved") || when.contains("after") {
                    for line in &mut one.sounds {
                        let mut parts: Vec<&str> = line.split('|').collect();
                        for at in 8..13 {
                            parts[at] = "";
                        }
                        *line = parts.join("|");
                    }
                }
                for line in &mut one.sounds {
                    *line = line.replace("|error NullReferenceException|", "|error|").replace("|error ArgumentOutOfRangeException|", "|error|");
                }
            }
            let what = |field: &str| format!("{path} {when}: {field}");
            self.same(&what("failed"), found.failed, expected.failed);
            if found.failed != expected.failed {
                continue;
            }
            self.same(&what("format"), &found.format_info, &expected.format_info);
            self.same(&what("counts"), (found.event_count, found.generated_count), (expected.event_count, expected.generated_count));
            self.same(&what("fev info"), &found.fev_info, &expected.fev_info);
            self.same(&what("alias"), &found.file_alias, &expected.file_alias);
            self.same(&what("status"), &found.status, &expected.status);
            self.same(&what("in project"), found.in_project, expected.in_project);
            self.same(&what("sounds count"), found.sounds.len(), expected.sounds.len());
            for (found, expected) in found.sounds.iter().zip(&expected.sounds) {
                self.same(&what("sound"), found, expected);
            }
            self.same(&what("events count"), found.events.len(), expected.events.len());
            for (found, expected) in found.events.iter().zip(&expected.events) {
                self.same(&what("event"), found, expected);
            }
        }
    }
}

fn lines_of(found: &Value) -> Vec<String> {
    let line = |found: &Value| {
        let (label, event, link) = (&found["label"], &found["event"], &found["link"]);
        let [label, event, link] = [label, event, link].map(|text| text.as_str().unwrap());
        format!("{label}|{}|{link}", type_and_id(parse_sound_id(event)))
    };
    found.as_array().unwrap().iter().map(line).collect()
}

fn check_one(name: &str, case: &Case2, report: &mut Report) {
    let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let mut world = World::new(game(&case.game), &files);
    let overview = world.call("sound/overview", Value::Null);
    report.same("bank count", overview["bankCount"].as_u64(), Some(case.bank_count as u64));
    report.same("streamed count", overview["streamedCount"].as_u64(), Some(case.streamed_wem_count as u64));
    let wanted: HashSet<&str> = case.list.iter().map(|line| line.split('|').next().unwrap()).collect();
    let list: Vec<String> = world.read(|project, sounds| {
        let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
        let banks = sounds.files().banks.iter().filter(|bank| wanted.contains(bank.path.as_str()));
        banks.map(|bank| {
            let kind = match bank.kind {
                backend::BankKind::Fsb => "Fsb",
                backend::BankKind::FsbBinder => "FsbBinder",
                backend::BankKind::Wwise => "WwiseBank",
            };
            format!("{}|{}|{}|{}|{kind}|{}", bank.path, bank.name, bank.group, bank.language, text(name_of_bank(aliases, &bank.name)))
        }).collect()
    });
    report.same("list", &list, &case.list);
    if list.len() != case.list.len() {
        return;
    }
    report.banks(&case.opened, &world, "read");

    let count = world.try_task("sound/index", Value::Null).map_or(-1, |count| count.as_i64().unwrap());
    report.same("index count", count, case.index_count);
    if count >= 0 && case.index_count >= 0 {
        for (text, expected) in &case.index {
            report.same(&format!("search {text:?}"), lines_of(&world.task("sound/search", json!(text))), expected.clone());
        }
        for find in &case.finds {
            let args = match find.r#type {
                Some(of) => json!({ "number": find.number, "soundType": of }),
                None => json!({ "number": find.number }),
            };
            report.same(&format!("find {args}"), lines_of(&world.task("sound/find", args)), find.found.clone());
        }
    }

    for (number, round) in case.rounds.iter().enumerate() {
        let when = |what: &str| format!("round {number}: {what}");
        let before = world.files();
        world.edit(|project| {
            let doc = project.parts.get::<Sounds>()?.edits_doc();
            project.drop_touching(doc)
        });
        for op in &round.ops {
            let parts: Vec<&str> = op.split('|').collect();
            match parts[0] {
                "undo" => _ = world.edit(|project| project.undo(HISTORY)),
                "redo" => _ = world.edit(|project| project.redo(HISTORY)),
                "write" => fs::write(world.folder.join(parts[1]), from_base64(parts[2])).unwrap(),
                kind => {
                    let loaded = world.load(parts[1]);
                    let sound = loaded.sound_id(parts[2].parse().unwrap());
                    let args = json!({ "history": HISTORY, "sound": sound });
                    if kind == "discard" {
                        world.call("sound/discard", args);
                        continue;
                    }
                    let result = match world.try_task("sound/revert", args) {
                        Ok(_) => "ok",
                        Err(error) if error.code == ErrorCode::NotFound => "none",
                        Err(_) => "throws",
                    };
                    report.same(&when(op), result, parts[3]);
                }
            }
        }
        let edits = world.call("sound/overview", Value::Null)["editCount"].as_u64().unwrap() as usize;
        report.same(&when("edit count"), edits, round.count);
        if edits != round.count {
            return;
        }
        if edits == 0 {
            continue;
        }
        world.task("sound/find-edited-banks", Value::Null);
        let sorted = |list: &[String]| { let mut list = list.to_vec(); list.sort(); list };
        report.same(&when("pending"), sorted(&world.unsaved()), sorted(&round.pending));
        let affected: Vec<String> = world.read(|_, sounds| {
            let banks = sounds.files().banks.iter().enumerate();
            banks.filter(|(index, _)| sounds.is_edited(*index)).map(|(_, bank)| bank.path.as_str().to_owned()).collect()
        });
        report.same(&when("affected"), &affected, &round.affected);
        report.banks(&round.unsaved, &world, &when("unsaved"));
        let done = world.save();
        report.same(&when("saved"), done.failed.is_empty(), round.ok);
        let mut unreadable = round.unreadable.clone();
        unreadable.retain(|bank| !done.warnings.iter().any(|warning| warning.contains(bank.as_str())));
        report.same(&when("not warned of"), unreadable, Vec::new());
        report.same(&when("warnings"), done.warnings.len(), usize::from(!round.unreadable.is_empty()));
        let saved = world.changed(&before);
        let really: Vec<_> = saved.keys().cloned().collect();
        if std::env::var("SHOW_SAVED").is_ok() && done.saved.len() != really.len() {
            println!("SAVED {} round {number}: report {:?}, files that changed {really:?}, warnings {:?}", report.0, done.saved, done.warnings.len());
        }
        report.same(&when("files"), saved.keys().collect::<Vec<_>>(), round.saved.keys().collect::<Vec<_>>());
        for (file, data) in &saved {
            if let Some(expected) = round.saved.get(file) {
                let expected = from_base64(expected);
                let first = data.iter().zip(&expected).position(|(a, b)| a != b);
                report.same(&when(&format!("content of {file}, first difference at {first:?}")), digest(data), digest(&expected));
            }
        }
        if !done.failed.is_empty() {
            break;
        }
        report.same(&when("unsaved after"), world.unsaved().len(), 0);
        report.same(&when("edits after"), world.call("sound/overview", Value::Null)["editCount"].as_u64(), Some(0));
        report.banks(&round.after, &world, &when("after"));
    }
    if let Some(reopened) = &case.reopened {
        world.open();
        report.banks(reopened, &world, "reopened");
    }
    let _ = name;
}

#[test]
fn random_projects() {
    let folder = PathBuf::from(std::env::var("RANDOM_OUT").unwrap());
    let only = std::env::var("ONLY").ok();
    let mut names: Vec<_> = fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).collect();
    names.sort();
    names.retain(|path| only.as_ref().is_none_or(|only| path.file_stem().unwrap().to_str() == Some(only)));
    let next = AtomicUsize::new(0);
    let all = Mutex::new((Vec::new(), 0usize, 0usize));
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(path) = names.get(next.fetch_add(1, Relaxed)) {
                    let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
                    let case: Case2 = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
                    let mut report = Report(format!("{name} ({}, {:?})", case.game, case.notes), Vec::new(), 0);
                    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_one(&name, &case, &mut report)));
                    if let Err(panic) = run {
                        let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|t| (*t).to_owned()));
                        report.1.push(format!("{}: PANIC {}", report.0, text.unwrap_or_default()));
                    }
                    let mut all = all.lock().unwrap();
                    all.2 += report.2;
                    all.1 += usize::from(!report.1.is_empty());
                    all.0.append(&mut report.1);
                }
            });
        }
    });
    let (found, cases, compared) = all.into_inner().unwrap();
    let text = found.join("\n");
    fs::write(std::env::var("REPORT").unwrap_or("/tmp/check-ed-a/report.txt".into()), &text).unwrap();
    println!("{} projects, {compared} comparisons, {} differences in {cases} projects", names.len(), found.len());
}
