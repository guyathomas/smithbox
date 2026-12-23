#!/bin/bash
# One deliberate fault at a time in the worktree, then the tests of the crate. $1.. = names of faults (default: all)
W=/home/user/check-ed-b; B=$W/tauri/crates/ed-sound/src/backend; OUT=/tmp/check-ed-b/faults
export CARGO_TARGET_DIR=/home/user/target-slot-5 TMPDIR=/tmp/check-ed-b/tmp
export VGMSTREAM_CLI=/tmp/claude-0/-home-user/2072cb61-d9f5-58a3-94e1-4c44145d1546/scratchpad/vgm/linux/vgmstream-cli
only=" $* "
fault() { # name file old new
  [[ "$only" != "  " && "$only" != *" $1 "* ]] && return
  cd $W/tauri || exit 1
  OLD="$3" NEW="$4" perl -0pi -e 's/\Q$ENV{OLD}\E/$ENV{NEW}/' $B/$2
  if git -C $W diff --quiet; then echo "$1: NOT APPLIED"; return; fi
  git -C $W diff > $OUT/$1.diff
  timeout -k 5 240 cargo test -q -p ed-sound -- --include-ignored > $OUT/$1.log 2>&1; code=$?
  git -C $W checkout -q -- tauri/crates/ed-sound/src/backend
  failed=$(grep -a "^test .*FAILED\|^    [a-z_:]*$" $OUT/$1.log | sed 's/^ *//' | sort -u | tr '\n' ' ')
  grep -aq "^error\(\[\|:\)" $OUT/$1.log && ! grep -aq "test result\|running" $OUT/$1.log && failed="DOES NOT COMPILE"
  if [ $code = 0 ]; then echo "$1: SURVIVES"; elif [ $code = 124 ] || [ $code = 137 ]; then echo "$1: caught (hangs)  $failed"; else echo "$1: caught: $failed"; fi
}
NL=$'\n'
# player.rs
fault copy_first_piece player.rs 'if out.len() == 0 || piece.is_empty() {' 'if out.len() == 0 || !piece.is_empty() {'
fault begin_at_once player.rs 'const BEGIN: f64 = 0.25;' 'const BEGIN: f64 = 0.0;'
fault stop_wakes_nobody player.rs "            playing.state = PlayerState::Stopped;${NL}        }${NL}        self.0.changed.notify_all();" "            playing.state = PlayerState::Stopped;${NL}        }"
fault no_volume player.rs '/ 32768.0 * volume' '/ 32768.0'
fault position_beyond_count player.rs '.min(heard.count as f64)' ''
fault position_before_origin player.rs '.max(self.origin as f64)' ''
fault lost_stays player.rs "            playing.is_lost = false;${NL}            playing.pcm.format" '            playing.pcm.format'
fault run_ends_newer_session player.rs "        if playing.session != session {${NL}            return;${NL}        }${NL}        match result" '        match result'
fault failed_counts_as_decoded player.rs ' && playing.state != PlayerState::Failed;' ';'
fault device_buffer_not_cleared player.rs "            out.fill(0.0);${NL}            let Some(inner)" '            let Some(inner)'
fault no_wait_for_the_end player.rs 'end.filter(|end| *end > Instant::now())' 'end.filter(|_| false)'
fault lost_for_ever player.rs 'const MAX_LOST: usize = 3;' 'const MAX_LOST: usize = usize::MAX;'
fault fill_of_older_session player.rs "            if playing.session == session {${NL}                playing.fill" "            if true {${NL}                playing.fill"
fault seek_beyond_end player.rs '.min(last);' '.min(usize::MAX - last);'
fault part_is_nothing player.rs 'if playing.pcm.samples == 0 {' 'if true {'
fault seek_does_not_restart player.rs 'PlayerState::Stopped if playing.pcm.is_complete && playing.pcm.samples > 0' 'PlayerState::Stopped if false && playing.pcm.is_complete'
# decode.rs
fault no_kill decode.rs '        let _ = self.child.kill();' ''
fault errors_not_drained decode.rs '    let _ = io::copy(&mut errors, &mut io::sink());' ''
fault loops_not_ignored decode.rs '&["-i", "-p"]' '&["-p"]'
fault header_padding decode.rs ' + u64::from(size & 1)' ''
fault status_ignored decode.rs 'if status.success() {' 'if status.success() || !self.name.is_empty() {'
fault folder_stays decode.rs 'let _ = fs::remove_dir(&self.folder);' ''
fault temp_file_stays decode.rs 'if let Err(error) = fs::remove_file(&self.0) {' 'if let Err(error) = fs::metadata(&self.0) {'
fault first_sound_of_the_file decode.rs 'if source.number > 0 {' 'if source.number > 1000 {'
# export.rs
fault export_not_cancelled export.rs "        cx.check()?;${NL}        let count = input.read" '        let count = input.read'
fault part_stays export.rs 'let _ = fs::remove_file(&part);' ''
fault empty_is_done export.rs 'match is_empty {' 'match is_empty && path.as_os_str().is_empty() {'
# output.rs
fault delay_without_waiting output.rs 'delay + Duration::from_secs_f64(waiting as f64 / f64::from(self.from.rate))' 'delay + Duration::from_secs_f64(waiting as f64 * 0.0)'
fault mix_too_loud output.rs '*gain /= loudest' '*gain /= loudest.min(1.0)'
fault filter_without_phase output.rs 'self.phase = (phase % u64::from(self.to)) as u32;' 'self.phase = 0;'
# mod.rs
fault banks_read_twice mod.rs 'let _reading = wait_for(&bank.reading, &check)?;' 'let _reading = wait_for(&Default::default(), &check).map(|_| ())?;'
fault old_bank_placed mod.rs '.generation == generation;' '.generation >= generation;'
fault load_during_save mod.rs 'if project.is_saving() {' 'if project.is_saving() && false {'
fault load_does_not_wait mod.rs '    wait_for_saves(cx)?;' ''
fault cancelled_is_failed mod.rs 'error.code == sb_contract::ErrorCode::Cancelled' 'error.code == sb_contract::ErrorCode::Unsupported'
fault cancelled_stays_loading mod.rs 'cx.uncancellable().edit(finish)' 'cx.edit(finish)'
fault result_of_older_load mod.rs 'if Arc::ptr_eq(&sounds.files, files) {' 'if true {'
# edits.rs
fault newer_edit_dropped edits.rs 'is_some_and(|now| Arc::ptr_eq(now, edit))' 'is_some_and(|now| Arc::ptr_eq(now, edit) || true)'
fault history_stays edits.rs 'project.drop_touching(edits_doc)' 'Ok::<_, AppError>(edits_doc)'
fault saved_after_first_file edits.rs 'saved.left.fetch_sub(1, Relaxed) == 1' 'saved.left.fetch_sub(1, Relaxed) >= 1'
fault player_goes_on_after_replace edits.rs '            sounds.player.stop();' ''
fault bank_stays_after_save edits.rs '            sounds.unload_bank(bank);' '            let _ = bank;'
fault size_after_failed_save edits.rs 'if let Some(size) = self.old_streamed_size.get() {' 'if let Some(size) = self.old_streamed_size.get().filter(|_| false) {'
fault finish_of_older_load edits.rs 'if !Arc::ptr_eq(&sounds.files, &self.files) {' 'if false {'
# commands.rs, cached.rs
fault play_number_keeps_old commands.rs '    cx.edit(|project| control(project, Player::stop))?;' ''
fault relative_folder commands.rs 'match folder.is_absolute() {' 'match folder.is_absolute() || true {'
fault cached_wait_not_cancelled cached.rs '        check()?;' '        let _ = check;'
