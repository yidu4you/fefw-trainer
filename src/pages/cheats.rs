// SPDX-License-Identifier: GPL-3.0-only
// Based on EmblemWeave (c) 2026 XiON, commit c48c9400ba1d445a9e772f6622d23d058a404913.
// Modified by etree, 2026-11. See NOTICE.md for the list of changes.

//! Cheats: Atmosphere cheat codes to switch on and off, and Cheat Engine
//! tables with live, editable and freezable values.

use crate::cheats::{self, Code, Entry, Memory, Table, ScanCancelToken, ScanProgress, ScanUnitsConfig};
use crate::theme;
use crate::widgets::{self, Tone};
use crate::App;
use eframe::egui::{self};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct UnitScanResult { units:Vec<u64>, progress:ScanProgress, report:Result<PathBuf,String> }

struct CodeFile {
    name: String,
    path: PathBuf,
    codes: Vec<Code>,
    error: Option<String>,
}

struct TableState {
    table: Table,
    path: PathBuf,
    symbols: HashMap<String, u64>,
    /// Script entries switched on, by id.
    active: HashSet<String>,
    edits: HashMap<String, String>,
    frozen: HashMap<String, (u64, Vec<u8>)>,
    notes: HashMap<String, String>,
    /// Pattern searches still running, by entry id.
    pending: HashMap<String, Arc<Mutex<Option<Vec<(String, Option<u64>)>>>>>,
}

#[derive(Default)]
pub struct Ui {
    loaded: bool,
    session_init: bool,
    files: Vec<CodeFile>,
    enabled: HashMap<String, Vec<String>>,
    new_name: String,
    new_codes: String,
    tables: Vec<TableState>,
    runner: Option<cheats::Handle>,
    /// Unit records found in the game's memory, and the search under way.
    units: Vec<u64>,
    searching: Option<Arc<Mutex<Option<Result<UnitScanResult, String>>>>>,
    /// Cancellation token for the unit scan.
    scan_cancel: Option<Arc<ScanCancelToken>>,
    /// Progress of the current unit scan.
    scan_progress: Option<Arc<Mutex<ScanProgress>>>,
    /// When the scan started.
    scan_start: Option<Instant>,
    last_scan: Option<ScanProgress>,
    scan_report: Option<PathBuf>,
    /// Per unit: infinite HP, quick level-up, max stats.
    unit_cheats: HashMap<u64, [bool; 3]>,
    hp_targets:HashMap<u64,u16>,
    /// Item pickup multiplier and its live convoy search.
    item_factor: u32,
    item_on: bool,
    item_status: String,
    item_search: Option<Arc<Mutex<Option<Result<cheats::ItemMultiplier, String>>>>>,
    /// Free-time clock hold (the game's turn currency) and its search.
    clock_on: bool,
    clock_status: String,
    clock_search: Option<Arc<Mutex<Option<Result<cheats::ClockFreeze, String>>>>>,
}

impl Ui {
    /// Forget the units of the game that just stopped: their records live at
    /// different addresses in the next run.
    pub fn reset_units(&mut self) {
        self.units.clear();
        self.unit_cheats.clear();self.hp_targets.clear();
        self.searching = None;
        self.scan_cancel = None;
        self.scan_progress = None;
        self.scan_start = None;
        self.last_scan = None;
        self.scan_report = None;
        self.item_on = false;
        self.item_search = None;
        self.item_status = "게임에서 세이브를 불러온 뒤 아이템 배수를 다시 켜세요.".into();
        self.clock_on = false;
        self.clock_search = None;
        self.clock_status = "게임에서 세이브를 불러온 뒤 시계 고정을 다시 켜세요.".into();
    }
}

fn load(ui_state: &mut Ui, dir: &std::path::Path) {
    ui_state.files.clear();
    ui_state.tables.clear();
    ui_state.enabled = cheats::load_enabled(dir);
    if !ui_state.session_init { ui_state.enabled.clear(); ui_state.session_init = true; }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    entries.sort();
    for path in entries {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match ext.as_str() {
            "txt" => {
                let (codes, error) = match cheats::parse_codes(&text) {
                    Ok(c) => (c, None),
                    Err(e) => (Vec::new(), Some(e)),
                };
                ui_state.files.push(CodeFile { name, path, codes, error });
            }
            "ct" => {
                if let Ok(table) = cheats::parse_table(&name, &text) {
                    ui_state.tables.push(TableState {
                        table,
                        path,
                        symbols: HashMap::new(),
                        active: HashSet::new(),
                        edits: HashMap::new(),
                        frozen: HashMap::new(),
                        notes: HashMap::new(),
                        pending: HashMap::new(),
                    });
                }
            }
            _ => {}
        }
    }
    if ui_state.item_factor < 2 {
        ui_state.item_factor = 3;
    }
    ui_state.loaded = true;
}

fn copy_in(dir: &std::path::Path, from: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let to = dir.join(from.file_name().ok_or("파일 이름이 없습니다")?);
    std::fs::copy(from, &to).map_err(|e| format!("파일 복사 실패: {} · {e}", from.display()))?;
    Ok(())
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = app.config.theme.palette();

    let Some(dir) = cheats::dir() else { return };
    let mut message: Option<(String, Tone)> = None;
    if !app.cheats_ui.loaded {
        load(&mut app.cheats_ui, &dir);
    }
    #[cfg(windows)]
    if app.cheats_ui.runner.is_none() {
        app.cheats_ui.runner = Some(cheats::start());
    }
    let game = cheats::game();
    // Live values only exist while the game runs; with no game attached the
    // page is a still list and needs no frames of its own.
    if game.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }

    // ------------------------------------------------------- quick cheats
    // The same switches the in-game menu's Quick tab has (F10); they need the
    // game running to find its units, so they are also offered here rather
    // than only behind the in-game menu.
    if app.tab == 0 { quick(app, ui); }
    if app.tab == 1 { toolbox(app, ui); }

    // ------------------------------------------------------------ codes
    let mut enabled_changed = false;
    if app.tab == 2 { widgets::section(ui, &p, "Cheat codes (Atmosphere format)", |ui| {
        if app.cheats_ui.files.is_empty() {
            ui.label(crate::i18n::text("등록된 코드가 없습니다. 아래에 코드를 붙여 넣거나 TXT 파일을 가져오세요.").color(p.muted));
        }
        for f in &app.cheats_ui.files {
            ui.label(crate::i18n::text(&f.name).font(theme::semibold(18.0)).color(p.ink));
            if let Some(e) = &f.error {
                widgets::status_line(ui, &p, Tone::Bad, "파일을 읽지 못했습니다", e);
            }
            let on = app.cheats_ui.enabled.entry(f.name.clone()).or_default();
            for c in &f.codes {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    if c.master {
                        widgets::pill(ui, &p, "공통 코드", Tone::Accent);
                        ui.label(crate::i18n::text(&c.name).color(p.body)).on_hover_text(crate::i18n::tr("같은 파일의 다른 코드가 켜져 있을 때 함께 적용됩니다."));
                        return;
                    }
                    let mut is_on = on.contains(&c.name);
                    if widgets::toggle(ui, &p, &mut is_on).changed() {
                        if is_on {
                            on.push(c.name.clone());
                        } else {
                            on.retain(|n| n != &c.name);
                        }
                        enabled_changed = true;
                    }
                    ui.label(crate::i18n::text(&c.name).color(p.ink));
                    ui.label(crate::i18n::text(format!("코드 길이: {}개", c.words.len())).size(14.0).color(p.muted));
                });
            }
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                if widgets::button(ui, &p, "Edit file", true).clicked() {
                    let _ = std::process::Command::new("notepad").arg(&f.path).spawn();
                }
            });
            ui.add_space(6.0);
        }
        ui.separator();
        ui.label(crate::i18n::text("Add codes").font(theme::semibold(18.0)).color(p.ink));
        ui.label(
            crate::i18n::text("[이름] 다음 줄부터 16진수 코드를 입력하세요. 여러 항목을 한 번에 붙여 넣을 수 있습니다.")
                .size(14.0)
                .color(p.muted),
        );
        ui.horizontal(|ui| {
            ui.label(crate::i18n::text("File name"));
            ui.add(egui::TextEdit::singleline(&mut app.cheats_ui.new_name).hint_text("내 치트 코드").desired_width(200.0));
        });
        ui.add(egui::TextEdit::multiline(&mut app.cheats_ui.new_codes).font(egui::TextStyle::Monospace).desired_rows(6).desired_width(f32::INFINITY).hint_text("[치트 이름]\n여기에 해당 게임 빌드에 맞는 코드를 붙여 넣으세요."));
        ui.horizontal(|ui| {
            let parsed = cheats::parse_codes(&app.cheats_ui.new_codes);
            let ok = matches!(&parsed, Ok(c) if !c.is_empty());
            if widgets::button(ui, &p, "Add", ok).clicked() {
                let name = crate::mods::clean_name(if app.cheats_ui.new_name.trim().is_empty() { "codes" } else { app.cheats_ui.new_name.trim() });
                let path = dir.join(format!("{name}.txt"));
                let mut text = std::fs::read_to_string(&path).unwrap_or_default();
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(app.cheats_ui.new_codes.trim());
                text.push('\n');
                let _ = std::fs::create_dir_all(&dir);
                message = Some(match std::fs::write(&path, text) {
                    Ok(()) => (format!("저장 완료: {}", path.display()), Tone::Ok),
                    Err(e) => (format!("파일 저장 실패: {} · {e}", path.display()), Tone::Bad),
                });
                app.cheats_ui.new_codes.clear();
                app.cheats_ui.loaded = false;
            }
            if let Err(e) = &parsed {
                if !app.cheats_ui.new_codes.trim().is_empty() {
                    ui.label(crate::i18n::text(e).color(p.bad));
                }
            }
            if widgets::button(ui, &p, "Import .txt…", true).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("Atmosphere 치트 파일", &["txt"]).pick_file() {
                    message = Some(match copy_in(&dir, &f) {
                        Ok(()) => ("치트 파일을 가져왔습니다.".into(), Tone::Ok),
                        Err(e) => (e, Tone::Bad),
                    });
                    app.cheats_ui.loaded = false;
                }
            }
            if widgets::button(ui, &p, "Open cheats folder", true).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            if widgets::button(ui, &p, "Reload", true).clicked() {
                app.cheats_ui.loaded = false;
            }
        });
        ui.label(
            crate::i18n::text("이 PC 포트는 명령어 패치를 실시간으로 적용하지 못합니다. 데이터·포인터·조건 코드를 사용하세요. 버튼 조건은 첫 번째 XInput 컨트롤러를 읽습니다.")
                .size(14.0)
                .color(p.muted),
        );
    });
    }
    if enabled_changed {
        cheats::save_enabled(&dir, &app.cheats_ui.enabled);
    }

    // ------------------------------------------------------------ tables
    if app.tab == 3 { widgets::section(ui, &p, "Cheat Engine tables", |ui| {
        ui.horizontal(|ui| {
            if widgets::button(ui, &p, "Load table…", true).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("Cheat Engine 테이블", &["CT", "ct"]).pick_file() {
                    message = Some(match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| cheats::parse_table("", &t)).and_then(|_| copy_in(&dir, &f)) {
                        Ok(()) => ("테이블을 불러왔습니다.".into(), Tone::Ok),
                        Err(e) => (e, Tone::Bad),
                    });
                    app.cheats_ui.loaded = false;
                }
            }
        });
        ui.label(
            crate::i18n::text("상위 항목을 켜면 메모리 패턴을 검색하고 하위 값을 표시합니다. 새 값을 입력한 뒤 Enter로 적용하거나 ‘값 고정’을 선택하세요.")
                .size(14.0)
                .color(p.muted),
        );
        if app.cheats_ui.tables.is_empty(){ui.add_space(16.0);ui.label(crate::i18n::text("등록된 테이블이 없습니다.").font(theme::semibold(18.0)).color(p.ink));ui.label(crate::i18n::text("사용할 CT 파일을 불러오면 항목별 검색·편집·값 고정 기능이 여기에 표시됩니다.").size(14.0).color(p.body));}
        for (ti, t) in app.cheats_ui.tables.iter_mut().enumerate() {
            egui::CollapsingHeader::new(crate::i18n::text(&t.table.name).font(theme::semibold(18.0)).color(p.ink)).id_salt(("table", ti)).default_open(true).show(ui, |ui| {
                let entries = t.table.entries.clone();
                for e in &entries {
                    entry(ui, &p, t, e, None, game.as_ref(), &mut message);
                }
                if widgets::button(ui, &p, "Remove table", true).clicked() {
                    let _ = std::fs::rename(&t.path, t.path.with_extension("CT.removed"));
                    app.cheats_ui.loaded = false;
                }
            });
        }
    });

    }
    // Hand the switched-on codes and frozen values to the cheat thread.
    if let Some(r) = &app.cheats_ui.runner {
        let mut codes = Vec::new();
        for f in &app.cheats_ui.files {
            let on = app.cheats_ui.enabled.get(&f.name).cloned().unwrap_or_default();
            if on.is_empty() {
                continue;
            }
            codes.extend(f.codes.iter().filter(|c| c.master).cloned());
            codes.extend(f.codes.iter().filter(|c| !c.master && on.contains(&c.name)).cloned());
        }
        let freezes: Vec<(u64, Vec<u8>)> = app.cheats_ui.tables.iter().flat_map(|t| t.frozen.values().cloned()).collect();
        let mut s = r.lock().unwrap();
        s.codes = codes;
        s.freezes = freezes;
    }
    if let Some((text, tone)) = message {
        app.notify(text, tone);
    }
}

type Game = crate::cheats::process::Process;

fn entry(ui: &mut egui::Ui, p: &crate::theme::Palette, t: &mut TableState, e: &Entry, parent: Option<u64>, game: Option<&Arc<Game>>, message: &mut Option<(String, Tone)>) {
    let mut addr = None;
    let script = !e.scans.is_empty() || e.unsupported_script;
    let done = t.pending.get(&e.id).and_then(|s| s.lock().unwrap().take());
    if let Some(found) = done {
        t.pending.remove(&e.id);
        if !found.is_empty() && found.iter().all(|(_, a)| a.is_some()) {
            for (sym, a) in found {
                t.symbols.insert(sym, a.unwrap());
            }
            t.active.insert(e.id.clone());
            t.notes.insert(e.id.clone(), "검색 완료".into());
        } else {
            t.notes.insert(e.id.clone(), "패턴을 찾지 못했습니다. 해당 데이터가 게임에 표시된 뒤 다시 시도하세요.".into());
        }
    }
    if script {
        ui.horizontal(|ui| {
            let mut on = t.active.contains(&e.id) || t.pending.contains_key(&e.id);
            let r = widgets::toggle(ui, p, &mut on);
            ui.label(crate::i18n::text(&e.description).font(theme::semibold(18.0)).color(p.ink));
            if e.unsupported_script {
                ui.label(crate::i18n::text("지원하지 않는 스크립트 명령이 포함되어 있습니다.").size(14.0).color(p.warn));
            }
            if let Some(n) = t.notes.get(&e.id) {
                ui.label(crate::i18n::text(n).size(14.0).color(p.muted));
            }
            if r.changed() {
                if on {
                    match game {
                        None => *message = Some(("먼저 게임을 실행하세요. 실행 중인 게임에서 패턴을 검색합니다.".into(), Tone::Warn)),
                        Some(g) => {
                            let (g, scans) = (g.clone(), e.scans.clone());
                            let slot: Arc<Mutex<Option<Vec<(String, Option<u64>)>>>> = Default::default();
                            let out = slot.clone();
                            std::thread::spawn(move || {
                                let r = scans
                                    .iter()
                                    .map(|s| (s.symbol.to_ascii_lowercase(), cheats::aob_scan_parallel(g.as_ref(), cheats::GUEST_RANGE.0, cheats::GUEST_RANGE.1, &s.pattern)))
                                    .collect();
                                *out.lock().unwrap() = Some(r);
                            });
                            t.pending.insert(e.id.clone(), slot);
                            t.notes.insert(e.id.clone(), "게임 메모리를 검색하고 있습니다…".into());
                        }
                    }
                } else {
                    t.active.remove(&e.id);
                    t.pending.remove(&e.id);
                    for s in &e.scans {
                        t.symbols.remove(&s.symbol.to_ascii_lowercase());
                    }
                    t.notes.remove(&e.id);
                    let ids: Vec<String> = all_ids(e);
                    t.frozen.retain(|k, _| !ids.contains(k));
                }
            }
        });
    }
    if let Some(var) = e.var {
        addr = cheats::resolve(&e.address, parent, &t.symbols);
        ui.horizontal(|ui| {
            ui.add_space(if parent.is_some() { 24.0 } else { 0.0 });
            ui.label(crate::i18n::text(&e.description).color(p.body));
            match (addr, game) {
                (Some(a), Some(g)) => {
                    let mut buf = vec![0u8; var.size()];
                    let readable = g.read(a, &mut buf);
                    let value = if readable { var.format(&buf, e.signed) } else { "??".into() };
                    ui.label(crate::i18n::text(&value).font(theme::mono(13.0)).color(p.ink)).on_hover_text(format!("{a:#x}"));
                    let text = t.edits.entry(e.id.clone()).or_default();
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(90.0).hint_text("새 값"));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        match var.encode(text) {
                            Some(b) => {
                                if !g.write(a, &b) {
                                    *message = Some(("게임 메모리에 값을 쓰지 못했습니다.".into(), Tone::Bad));
                                }
                                if let Some(f) = t.frozen.get_mut(&e.id) {
                                    f.1 = b;
                                }
                            }
                            None => *message = Some((format!("입력한 값 {text:?}의 형식이 올바르지 않습니다."), Tone::Bad)),
                        }
                        text.clear();
                    }
                    let mut frozen = t.frozen.contains_key(&e.id);
                    if ui.add_enabled(readable, egui::Checkbox::new(&mut frozen, crate::i18n::text("Freeze"))).changed() {
                        if frozen {
                            t.frozen.insert(e.id.clone(), (a, buf));
                        } else {
                            t.frozen.remove(&e.id);
                        }
                    }
                }
                (None, _) => {
                    ui.label(crate::i18n::text("먼저 상위 항목을 켜세요.").size(14.0).color(p.muted));
                }
                (Some(_), None) => {
                    ui.label(crate::i18n::text("게임 실행 대기 중").size(14.0).color(p.muted));
                }
            }
        });
    } else if !script && !e.group && !e.address.is_empty() {
        addr = cheats::resolve(&e.address, parent, &t.symbols);
    }
    if e.children.is_empty() {
        return;
    }
    let child_parent = addr.or(parent);
    if script || e.group {
        egui::CollapsingHeader::new(if script { "Values".to_string() } else { e.description.clone() }).id_salt(("ce", &t.table.name, &e.id)).default_open(script && t.active.contains(&e.id)).show(ui, |ui| {
            for c in &e.children {
                entry(ui, p, t, c, child_parent, game, message);
            }
        });
    } else {
        ui.indent(("ce", &e.id), |ui| {
            for c in &e.children {
                entry(ui, p, t, c, child_parent, game, message);
            }
        });
    }
}

fn all_ids(e: &Entry) -> Vec<String> {
    let mut v = vec![e.id.clone()];
    for c in &e.children {
        v.extend(all_ids(c));
    }
    v
}

const QUICK: [(&str, &str); 3] = [
    ("Infinite HP", "목표 HP 칸에 지정한 값으로 현재 HP를 유지합니다. 최대 HP는 게임 화면에서 확인해 입력하세요."),
    ("Quick level-up", "0.25초마다 레벨을 1씩 올립니다. 최대 40까지 적용합니다."),
    ("Max stats", "기준 HP와 8개 능력치의 보정값을 200으로 설정합니다. 화면의 최종 수치는 병과·보너스에 따라 달라집니다."),
];

fn clock_text(value: &[u8]) -> String {
    if value.len() < 6 {
        return "세이브의 날짜·시간".into();
    }
    let year = u16::from_le_bytes([value[0], value[1]]);
    format!("{year:04}-{:02}-{:02} {:02}:{:02}", value[2], value[3], value[4], value[5])
}

/// Party-wide modifications derived from ReWeaver's save layout: convoy row
/// quantities and the free-time clock that gives each chapter its turns.
fn toolbox(app: &mut App, ui: &mut egui::Ui) {
    let p = app.config.theme.palette();
    if app.cheats_ui.runner.is_none() {
        app.cheats_ui.runner = Some(cheats::start());
    }
    if app.cheats_ui.item_factor < 2 {
        app.cheats_ui.item_factor = 3;
    }
    let game = cheats::game();
    if let Some(done) = app
        .cheats_ui
        .item_search
        .as_ref()
        .and_then(|s| s.lock().unwrap().take())
    {
        app.cheats_ui.item_search = None;
        match done {
            Ok(m) => {
                let (base, rows) = (m.base, m.slots.len());
                if let Some(r) = &app.cheats_ui.runner {
                    r.lock().unwrap().item_multiplier = Some(m);
                }
                app.cheats_ui.item_on = true;
                app.cheats_ui.item_status = format!("적용 중 · 수송대 {rows}개 슬롯 감시 · 주소 {base:#x}");
            }
            Err(e) => {
                app.cheats_ui.item_on = false;
                app.cheats_ui.item_status = e.clone();
                app.notify(e, Tone::Bad);
            }
        }
    }
    if let Some(done) = app
        .cheats_ui
        .clock_search
        .as_ref()
        .and_then(|s| s.lock().unwrap().take())
    {
        app.cheats_ui.clock_search = None;
        match done {
            Ok(c) => {
                let (n, text) = (c.addresses.len(), clock_text(&c.value));
                if let Some(r) = &app.cheats_ui.runner {
                    r.lock().unwrap().clock_freeze = Some(c);
                }
                app.cheats_ui.clock_on = true;
                app.cheats_ui.clock_status = format!("시계 고정 중 · {text} · 메모리 {n}곳");
            }
            Err(e) => {
                app.cheats_ui.clock_on = false;
                app.cheats_ui.clock_status = e.clone();
                app.notify(e, Tone::Bad);
            }
        }
    }

    widgets::section(ui, &p, "Party & free time", |ui| {
        ui.label(
            crate::i18n::text(
                "현재 게임의 세이브 폴더를 먼저 선택하세요. 아이템 목록과 저장 시점의 시계를 기준으로 적용 위치를 찾습니다.",
            )
            .size(14.0)
            .color(p.muted),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mut on = app.cheats_ui.item_on;
            if widgets::toggle(ui, &p, &mut on).changed() {
                if on {
                    match (game.clone(), crate::config::Config::save_dir()) {
                        (Some(g), Some(dir)) => {
                            let factor = app.cheats_ui.item_factor.max(2);
                            let slot: Arc<Mutex<Option<Result<cheats::ItemMultiplier, String>>>> = Default::default();
                            let out = slot.clone();
                            std::thread::spawn(move || {
                                let r = cheats::find_item_multiplier(g.as_ref(), &dir, factor);
                                *out.lock().unwrap() = Some(r);
                            });
                            app.cheats_ui.item_search = Some(slot);
                            app.cheats_ui.item_on = true;
                            app.cheats_ui.item_status = "현재 수송대의 아이템 목록을 찾고 있습니다…".into();
                        }
                        (None, _) => {
                            app.cheats_ui.item_on = false;
                            app.notify("먼저 게임에서 세이브를 불러오세요.", Tone::Warn);
                        }
                        (_, None) => {
                            app.cheats_ui.item_on = false;
                            app.notify("상단에서 현재 게임의 세이브 폴더를 선택하세요.", Tone::Warn);
                        }
                    }
                } else {
                    app.cheats_ui.item_on = false;
                    app.cheats_ui.item_search = None;
                    app.cheats_ui.item_status = "꺼짐".into();
                    if let Some(r) = &app.cheats_ui.runner {
                        r.lock().unwrap().item_multiplier = None;
                    }
                }
            }
            ui.label(crate::i18n::text("Item pickup multiplier").font(theme::semibold(18.0)).color(p.ink))
                .on_hover_text("같은 아이템이 이미 2개 이상 있는 스택에서 획득 증가분만 배수로 늘립니다. 새 슬롯과 개별 장비는 제외됩니다.");
            let mut factor = app.cheats_ui.item_factor.max(2);
            if ui
                .add(egui::DragValue::new(&mut factor).range(2..=9).speed(0.2))
                .on_hover_text("획득 증가분에 적용할 배수입니다. 2~9배로 설정할 수 있습니다.")
                .changed()
            {
                app.cheats_ui.item_factor = factor;
                if let Some(r) = &app.cheats_ui.runner {
                    if let Some(m) = r.lock().unwrap().item_multiplier.as_mut() {
                        m.factor = factor;
                    }
                }
            }
            ui.label(crate::i18n::text("×").color(p.muted));
        });
        ui.add_space(6.0);
        ui.label(crate::i18n::text("같은 아이템이 이미 2개 이상 있는 스택에서 획득 증가분만 배수로 늘립니다. 새 슬롯과 개별 장비는 제외됩니다.").size(14.0).color(p.body));
        if !app.cheats_ui.item_status.is_empty() {
            ui.label(crate::i18n::text(&app.cheats_ui.item_status).size(14.0).color(p.muted));
        }

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mut on = app.cheats_ui.clock_on;
            if widgets::toggle(ui, &p, &mut on).changed() {
                if on {
                    match (game.clone(), crate::config::Config::save_dir()) {
                        (Some(g), Some(dir)) => {
                            let slot: Arc<Mutex<Option<Result<cheats::ClockFreeze, String>>>> = Default::default();
                            let out = slot.clone();
                            std::thread::spawn(move || {
                                let r = cheats::find_clock_freeze(g.as_ref(), &dir);
                                *out.lock().unwrap() = Some(r);
                            });
                            app.cheats_ui.clock_search = Some(slot);
                            app.cheats_ui.clock_on = true;
                            app.cheats_ui.clock_status = "게임의 자유시간 시계를 찾고 있습니다…".into();
                        }
                        (None, _) => {
                            app.cheats_ui.clock_on = false;
                            app.notify("먼저 게임에서 세이브를 불러오세요.", Tone::Warn);
                        }
                        (_, None) => {
                            app.cheats_ui.clock_on = false;
                            app.notify("상단에서 현재 게임의 세이브 폴더를 선택하세요.", Tone::Warn);
                        }
                    }
                } else {
                    app.cheats_ui.clock_on = false;
                    app.cheats_ui.clock_search = None;
                    app.cheats_ui.clock_status = "꺼짐".into();
                    if let Some(r) = &app.cheats_ui.runner {
                        r.lock().unwrap().clock_freeze = None;
                    }
                }
            }
            ui.label(crate::i18n::text("Max action points (hold the free-time clock)")
                .font(theme::semibold(18.0))
                .color(p.ink))
                .on_hover_text("날짜·시간을 세이브 시점에 고정합니다. 자유시간 턴을 소비하는 6시간 경계를 넘지 않도록 유지합니다.");
        });
        if !app.cheats_ui.clock_status.is_empty() {
            ui.label(crate::i18n::text(&app.cheats_ui.clock_status).size(14.0).color(p.muted));
        }
        ui.label(
            crate::i18n::text(
                "자유시간 화면에서 먼저 저장한 뒤 켜세요. 저장 시점의 날짜·시간을 유지해 6시간마다 소비되는 턴의 진행을 막습니다. 행동 포인트 숫자를 직접 바꾸는 기능은 아닙니다.",
            )
            .size(14.0)
            .color(p.muted),
        );
    });
}

/// Quick cheats: per-unit switches for the units found in the game's memory.
pub fn quick(app: &mut App, ui: &mut egui::Ui) {
    let p = app.config.theme.palette();
    if app.cheats_ui.runner.is_none() {
        app.cheats_ui.runner = Some(cheats::start());
    }
    let game = cheats::game();
    widgets::section(ui, &p, "Units on the map", |ui| {
        ui.label(
            crate::i18n::text("맵을 불러온 뒤 ‘유닛 검색’을 누르세요. 검색은 최대 120초 동안 진행되며 언제든 취소할 수 있습니다.")
                .size(14.0)
                .color(p.muted),
        );
        ui.label(
            crate::i18n::text("검색 결과에는 적·NPC·복사본도 포함될 수 있습니다. 맵 이동이나 로드 전에는 전체 해제하고, 이동 후 다시 검색하세요.")
                .size(14.0)
                .color(p.body),
        );

        ui.add_space(10.0);
        ui.columns(3, |cols| {
            for (col,(name,help)) in cols.iter_mut().zip(QUICK.iter()) {
                egui::Frame::new().fill(p.panel_hi).corner_radius(8).inner_margin(14).show(col, |ui| {
                    ui.label(crate::i18n::text(*name).font(theme::semibold(17.0)).color(p.ink));
                    ui.add_space(6.0);ui.label(crate::i18n::text(*help).size(14.0).color(p.body));
                });
            }
        });ui.add_space(16.0);
        let busy = app.cheats_ui.searching.is_some();
        ui.horizontal(|ui| {
            if busy {
                // Show progress and cancel button while scanning.
                let cancel = app.cheats_ui.scan_cancel.clone();
                let progress = app.cheats_ui.scan_progress.clone();
                let start = app.cheats_ui.scan_start;

                let (completed, total, found, elapsed, cancelled, timed_out) = if let Some(p) = progress {
                    let pg = p.lock().unwrap();
                    (pg.completed_pieces, pg.total_pieces, pg.units_found, pg.elapsed_secs, pg.cancelled, pg.timed_out)
                } else {
                    (0, 0, 0, 0.0, false, false)
                };

                let status = if timed_out {
                    "검색 시간 초과"
                } else if cancelled {
                    "검색 취소됨"
                } else if total > 0 {
                    &format!("검색 중 · {}/{} 구간 · 후보 {}개 · {:.1}초", completed, total, found, elapsed)
                } else {
                    "검색 준비 중…"
                };

                if widgets::button(ui, &p, "Cancel", true).clicked() {
                    if let Some(c) = cancel {
                        c.cancel();
                    }
                }
                ui.label(crate::i18n::text(status).color(p.muted));
            } else {
                if widgets::button(ui, &p, "Find units", game.is_some()).clicked() {
                    if let Some(g) = game.clone() {
                        app.cheats_ui.units.clear();app.cheats_ui.unit_cheats.clear();app.cheats_ui.hp_targets.clear();app.cheats_ui.last_scan=None;app.cheats_ui.scan_report=None;
                        if let Some(r)=&app.cheats_ui.runner{r.lock().unwrap().units.clear();}
                        let cancel = Arc::new(ScanCancelToken::new());
                        let progress = Arc::new(Mutex::new(ScanProgress {
                            total_pieces: 0,
                            completed_pieces: 0,
                            units_found: 0,
                            elapsed_secs: 0.0,
                            cancelled: false,
                            timed_out: false,
                            ..Default::default()
                        }));
                        let start = Instant::now();
                        let out_cancel = cancel.clone();
                        let out_progress = progress.clone();
                        let slot: Arc<Mutex<Option<Result<UnitScanResult, String>>>> = Default::default();
                        let out_slot = slot.clone();

                        std::thread::spawn(move || {
                            let config = ScanUnitsConfig::default();
                            let (units, prog) = cheats::scan_units(g.as_ref(), config, Some(&out_cancel), Some(&out_progress));
                            let report = cheats::write_scan_report(g.pid, &prog);
                            let result = Ok(UnitScanResult { units, progress:prog, report });
                            *out_slot.lock().unwrap() = Some(result);
                        });

                        app.cheats_ui.searching = Some(slot);
                        app.cheats_ui.scan_cancel = Some(cancel);
                        app.cheats_ui.scan_progress = Some(progress);
                        app.cheats_ui.scan_start = Some(start);
                    }
                }
            }
            if game.is_none() {
                ui.label(crate::i18n::text("먼저 게임을 실행하세요.").color(p.muted));
            }
        });

        // Check for completed scan.
        if let Some(done) = app.cheats_ui.searching.as_ref().and_then(|s| s.lock().unwrap().take()) {
            app.cheats_ui.searching = None;
            app.cheats_ui.scan_cancel = None;
            app.cheats_ui.scan_progress = None;
            app.cheats_ui.scan_start = None;
            match done {
                Ok(result) => {
                    let p=result.progress;let count=result.units.len();app.cheats_ui.last_scan=Some(p);
                    app.cheats_ui.units=result.units.into_iter().take(40).collect();
                    app.cheats_ui.unit_cheats.retain(|k,_|app.cheats_ui.units.contains(k));app.cheats_ui.hp_targets.retain(|k,_|app.cheats_ui.units.contains(k));
                    let status=if p.cancelled{"검색 취소"}else if p.timed_out{"시간 제한 도달"}else if p.budget_limited{"용량 제한 도달"}else{"검색 완료"};
                    let note=if count==0{"문제 해결 정보에서 검색 진단을 확인할 수 있습니다."}else if p.cancelled||p.timed_out||p.budget_limited{"발견한 후보까지 표시합니다."}else{"게임 화면의 수치와 대조해 선택하세요."};
                    match result.report {Ok(path)=>app.cheats_ui.scan_report=Some(path),Err(e)=>app.notify(format!("진단 파일 저장 실패: {e}"),Tone::Bad)}
                    app.notify(format!("{status}: 후보 {count}개 · {note}"),if count==0||p.cancelled||p.timed_out||p.budget_limited{Tone::Warn}else{Tone::Ok});
                }
                Err(e) => {
                    app.notify(format!("유닛 검색 실패: {e}"), Tone::Bad);
                }
            }
        }

        if let Some(stats)=app.cheats_ui.last_scan {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(crate::i18n::text("문제 해결 정보").size(14.0).color(p.muted)).default_open(false).show(ui,|ui|{
                ui.label(crate::i18n::text(format!("검색 단계: {} · 읽기 {:.1} MiB · 읽기 불가 {:.1} MiB",stats.phase,stats.scanned_bytes as f64/1048576.0,stats.unreadable_bytes as f64/1048576.0)).size(14.0).color(p.body));
                if let Some(path)=&app.cheats_ui.scan_report{if widgets::button(ui,&p,"검색 진단 파일 열기",true).clicked(){let _=std::process::Command::new("notepad").arg(path).spawn();}}
            });
        }

        if app.cheats_ui.units.is_empty(){ui.add_space(20.0);ui.label(crate::i18n::text("검색된 유닛이 없습니다.").font(theme::semibold(18.0)).color(p.ink));ui.label(crate::i18n::text("게임에서 맵을 연 뒤 검색하면 후보별 현재 HP·레벨과 목표 HP 입력란이 표시됩니다.").size(14.0).color(p.body));}
        let Some(g) = game.as_deref() else { return };
        egui::Grid::new("quick-units").num_columns(7).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
            if !app.cheats_ui.units.is_empty() {
                for h in ["후보", "Lv", "현재 HP", "목표 HP", QUICK[0].0, QUICK[1].0, QUICK[2].0] {
                    ui.label(crate::i18n::text(h).font(theme::semibold(18.0)).color(p.muted));
                }
                ui.end_row();
            }
            for (n, &a) in app.cheats_ui.units.iter().enumerate() {
                let mut b = [0u8; cheats::unit::LEN];
                if !g.read(a, &mut b) || !cheats::looks_like_unit(&b) {
                    continue;
                }
                let hp = u16::from_le_bytes([b[0x20], b[0x21]]);
                let level = b[cheats::unit::LEVEL as usize];
                let on = app.cheats_ui.unit_cheats.entry(a).or_default();
                ui.label(crate::i18n::text(format!("{}",n+1)).color(p.ink));
                ui.label(crate::i18n::text(format!("{level}")).size(16.0));
                ui.label(crate::i18n::text(format!("{hp}")).size(16.0));
                let target=app.cheats_ui.hp_targets.entry(a).or_insert(hp.max(1));
                ui.add(egui::DragValue::new(target).range(1..=999)).on_hover_text("게임 화면의 최대 HP를 확인해 입력하세요. HP 유지는 이 값으로 고정합니다.");
                for (i, (_, help)) in QUICK.iter().enumerate() {
                    widgets::toggle(ui, &p, &mut on[i]).on_hover_text(*help);
                }
                ui.end_row();
            }
        });
    });
    // The cheat thread holds each switched-on cheat every tick, so they keep
    // applying while the menu is closed and to a unit that has just died.
    if let Some(r) = &app.cheats_ui.runner {
        let mut s = r.lock().unwrap();
        s.units = app
            .cheats_ui
            .unit_cheats
            .iter()
            .filter(|(a, on)| app.cheats_ui.units.contains(a) && on.iter().any(|x| *x))
            .map(|(a, on)| (*a, cheats::UnitCheats { infinite_hp: on[0], hp_target:app.cheats_ui.hp_targets.get(a).copied().unwrap_or(0), quick_level: on[1], max_stats: on[2] }))
            .collect();
        s.freezes.retain(|(a, _)| !app.cheats_ui.units.iter().any(|u| *a >= *u && *a < *u + cheats::unit::LEN as u64));
        if s.rejected > 0 {
            let n = s.rejected;
            ui.label(crate::i18n::text(format!("메모리 쓰기 {n}회가 거부되었습니다. 유닛의 위치가 바뀌었을 수 있으니 다시 검색하세요.")).size(14.0).color(p.warn));
        }
    }
}

impl Ui {
 pub fn runner_handle(&self)->Option<cheats::Handle>{self.runner.clone()}
 pub fn stop_all(&mut self,dir:&std::path::Path){
  if let Some(c)=&self.scan_cancel{c.cancel();}
  self.reset_units();self.enabled.clear();self.session_init=true;
  for t in &mut self.tables{t.active.clear();t.symbols.clear();t.frozen.clear();t.pending.clear();t.edits.clear();t.notes.clear();}
  if let Some(r)=&self.runner{let mut s=r.lock().unwrap();s.codes.clear();s.freezes.clear();s.units.clear();s.item_multiplier=None;s.clock_freeze=None;s.rejected=0;}
  cheats::save_enabled(dir,&self.enabled);
 }
}

#[cfg(test)]mod standalone_tests{
 use super::*;
 #[test]fn emergency_stop_clears_pending_and_active_writes(){
  let dir=std::env::temp_dir().join(format!("fefw-stop-test-{}",std::process::id()));let mut u=Ui::default();
  u.runner=Some(Default::default());u.enabled.insert("test.txt".into(),vec!["test".into()]);u.unit_cheats.insert(123,[true,true,true]);
  let cancel=Arc::new(ScanCancelToken::new());u.scan_cancel=Some(cancel.clone());u.item_on=true;u.clock_on=true;
  {let r=u.runner.as_ref().unwrap();let mut s=r.lock().unwrap();s.codes=cheats::parse_codes("[test]\n04100000 00000000 00000001").unwrap();s.freezes.push((123,vec![1]));s.units.push((123,cheats::UnitCheats{infinite_hp:true,..Default::default()}));}
  u.stop_all(&dir);assert!(cancel.is_cancelled());assert!(u.enabled.is_empty());assert!(u.unit_cheats.is_empty());assert!(!u.item_on&&!u.clock_on);
  {let s=u.runner.as_ref().unwrap().lock().unwrap();assert!(s.codes.is_empty()&&s.freezes.is_empty()&&s.units.is_empty());}
  let _=std::fs::remove_file(dir.join("enabled.json"));let _=std::fs::remove_dir(&dir);
 }
}
