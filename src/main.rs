// SPDX-License-Identifier: GPL-3.0-only
// Based on EmblemWeave (c) 2026 XiON, commit c48c9400ba1d445a9e772f6622d23d058a404913.
// Modified by etree, 2026-11. See NOTICE.md for the list of changes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code, unused_variables)]
mod cheats;
mod pages;
mod savefile;
mod theme;
mod widgets;
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Mutex,OnceLock};
static SETTINGS:OnceLock<Mutex<config::Config>>=OnceLock::new();
mod logo {
 pub const LOGO_XION:&[u8]=b"xion";pub const LOGO_ARCADE:&[u8]=b"arcade";pub const LOGO_FE:&[u8]=b"fe";
 pub const LOGO_EMBER:&[u8]=b"ember";pub const LOGO_VERDANT:&[u8]=b"verdant";pub const LOGO_FROST:&[u8]=b"frost";
}
mod i18n {
 #[derive(Clone,Copy)]pub enum Language{English,Japanese,Chinese}
 pub fn tr(s:&str)->String{match s {
 "Cheats"=>"치트", "Lv"=>"레벨",
 "Party & free time"=>"파티 · 자유시간",
 "Units on the map"=>"맵의 유닛",
 "Cheat codes (Atmosphere format)"=>"치트 코드 (Atmosphere 형식)",
 "Cheat Engine tables"=>"Cheat Engine 테이블",
 "Game running"=>"게임 실행 중", "Game not running"=>"게임 대기 중",
 "Infinite HP"=>"HP 유지", "Quick level-up"=>"빠른 레벨업", "Max stats"=>"능력치 보정 200",
 "Item pickup multiplier"=>"아이템 획득 배수",
 "Max action points (hold the free-time clock)"=>"자유시간 시계 고정",
 "Find units"=>"유닛 검색", "Cancel"=>"취소", "Add codes"=>"코드 추가", "File name"=>"파일 이름",
 "Add"=>"추가", "Import .txt…"=>"TXT 가져오기…", "Load table…"=>"CT 불러오기…",
 "Open cheats folder"=>"치트 폴더 열기", "Reload"=>"다시 읽기", "Freeze"=>"값 고정",
 "Edit file"=>"파일 편집", "Remove table"=>"테이블 제거", "Values"=>"값",
 _=>s}.into()}
 pub fn text(s:impl AsRef<str>)->eframe::egui::RichText{eframe::egui::RichText::new(tr(s.as_ref()))}
}
mod config {
 use super::*;
 #[derive(Clone,serde::Serialize,serde::Deserialize)]pub struct Config{
  #[serde(default)]pub theme:theme::Scheme,
  #[serde(default)]pub save_folder:Option<PathBuf>,
  #[serde(default="default_target")]pub target_exe:String,
  #[serde(default)]pub defaults_revision:u8,
 }
 fn default_target()->String{"fefw.exe".into()}
 impl Default for Config{fn default()->Self{Self{theme:Default::default(),save_folder:None,target_exe:default_target(),defaults_revision:1}}}
 impl Config{
  pub fn migrate_defaults(&mut self)->bool{let mut changed=false;if self.defaults_revision<1{self.target_exe=default_target();self.defaults_revision=1;changed=true;}if !matches!(self.target_exe.as_str(),"fefw.exe"|"ObeliskChamber.exe"){self.target_exe=default_target();changed=true;}changed}
  pub fn target_exe()->String{let value=SETTINGS.get().and_then(|s|s.lock().ok().map(|v|v.target_exe.clone())).unwrap_or_default();match value.as_str(){"fefw.exe"|"ObeliskChamber.exe"=>value,_=>default_target()}}
  pub fn save_dir()->Option<PathBuf>{let root=SETTINGS.get()?.lock().ok()?.save_folder.clone()?;saves::selected_dir(&root)}
 }
 pub fn file()->PathBuf{engine::run_dir().unwrap_or_default().join("trainer-settings.json")}
 pub fn store(c:&Config)->Result<(),String>{let data=serde_json::to_vec_pretty(c).map_err(|e|e.to_string())?;std::fs::write(file(),data).map_err(|e|e.to_string())}
}

mod engine{pub fn run_dir()->Option<std::path::PathBuf>{std::env::current_exe().ok()?.parent().map(|p|p.to_path_buf())}}
mod mods{pub fn clean_name(s:&str)->String{let s:String=s.chars().filter(|c|!c.is_control()&&!r#"<>:"/\|?*"#.contains(*c)).collect();let s=s.trim().trim_matches('.');if s.is_empty(){"codes".into()}else{s.chars().take(80).collect()}}}
mod saves {
 use std::path::{Path,PathBuf};use std::io::Read;
 pub fn available_slots(root:&Path)->Vec<(String,PathBuf)>{
  fn numeric(p:&Path)->bool{p.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.len()==3&&n.bytes().all(|c|c.is_ascii_digit()))}
  let start=if numeric(root){root.parent().unwrap_or(root).to_path_buf()}else{let p=root.join("account/0100000000000000706d635257464546");if p.is_dir(){p}else{root.to_path_buf()}};
  let mut out=Vec::new();if let Ok(entries)=std::fs::read_dir(start){for e in entries.flatten(){if e.file_type().is_ok_and(|t|t.is_dir())&&numeric(&e.path()){out.push((e.file_name().to_string_lossy().into_owned(),e.path()));}}}out.sort_by(|a,b|a.0.cmp(&b.0));out
 }
 pub fn selected_dir(root:&Path)->Option<PathBuf>{
  if root.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.len()==3&&n.bytes().all(|c|c.is_ascii_digit())){return Some(root.to_path_buf());}
  let slots=available_slots(root);if slots.is_empty(){Some(root.to_path_buf())}else if slots.len()==1{Some(slots[0].1.clone())}else{None}
 }
 pub fn slots(root:&Path)->Vec<(PathBuf,Option<std::time::SystemTime>)>{
  let account=root.join("account");let active=account.join("0100000000000000706d635257464546");
  let Some(start)=selected_dir(root) else { return Vec::new(); };
  let mut out=Vec::new();let mut stack=vec![(start,0)];
  while let Some((dir,depth))=stack.pop(){let Ok(items)=std::fs::read_dir(dir)else{continue};for e in items.flatten(){let p=e.path();let Ok(t)=e.file_type()else{continue};
   if t.is_dir()&&depth<8{let n=e.file_name().to_string_lossy().to_ascii_lowercase();if !n.contains("backup")&&!n.contains("profile")&&!n.ends_with(".bak")&&!n.ends_with(".orig"){stack.push((p,depth+1));}}
   else if t.is_file()&&p.extension().is_none(){let mut magic=[0;4];if let Ok(mut f)=std::fs::File::open(&p){if f.read_exact(&mut magic).is_ok()&&magic==[0xdd,0xbc,0xef,0xcd]{out.push((p,e.metadata().ok().and_then(|m|m.modified().ok())));}}}
  }}out.sort_by(|a,b|b.1.cmp(&a.1));out
 }
}
pub struct App{config:config::Config,cheats_ui:pages::cheats::Ui,message:Option<(String,widgets::Tone)>,pid:Option<u32>,tab:usize,#[cfg(feature="dev-tools")]preview:bool,#[cfg(feature="dev-tools")]frames:u32}
impl App {
 pub fn notify(&mut self,text:impl Into<String>,tone:widgets::Tone){self.message=Some((text.into(),tone));}
 fn store_config(&mut self){*SETTINGS.get().unwrap().lock().unwrap()=self.config.clone();if let Err(e)=config::store(&self.config){self.notify(format!("설정 저장 실패: {e}"),widgets::Tone::Bad);}}
 fn stop_all(&mut self){if let Some(dir)=cheats::dir(){self.cheats_ui.stop_all(&dir);}self.notify("모든 치트와 검색을 해제했습니다. 이미 변경된 수치는 복원하지 않습니다.",widgets::Tone::Warn);}
}
impl eframe::App for App {
 fn update(&mut self,ctx:&egui::Context,_frame:&mut eframe::Frame){
  #[cfg(feature="dev-tools")]
  if self.preview {
   self.frames+=1;if self.frames==8 { ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default())); }
   for e in ctx.input(|i|i.events.clone()) { if let egui::Event::Screenshot{image,..}=e {
    let bytes:Vec<u8>=image.pixels.iter().flat_map(|c|c.to_array()).collect();
    let _=image::save_buffer(format!("trainer-v03-tab{}.png",self.tab),&bytes,image.size[0] as u32,image.size[1] as u32,image::ColorType::Rgba8);
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
   }}
  }
  ctx.request_repaint_after(std::time::Duration::from_millis(200));
  let now=cheats::game().map(|p|p.pid);if self.pid.is_some()&&self.pid!=now{self.stop_all();}self.pid=now;
  let p=self.config.theme.palette();
  egui::TopBottomPanel::top("connection").frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(24,18))).show(ctx,|ui|{
   ui.horizontal(|ui|{
    ui.label(egui::RichText::new("FEFW 트레이너").font(theme::semibold(26.0)).color(p.ink));ui.label(egui::RichText::new(format!("v{}",env!("CARGO_PKG_VERSION"))).size(14.0).color(p.muted));ui.add_space(16.0);
    widgets::pill(ui,&p,if now.is_some(){"게임 연결됨"}else{"게임 실행 대기"},if now.is_some(){widgets::Tone::Ok}else{widgets::Tone::Neutral});
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.add(egui::Button::new(egui::RichText::new("모든 치트 해제").size(15.).color(p.ink)).fill(egui::Color32::from_rgb(94,46,57))).clicked(){self.stop_all();}});
   });ui.add_space(14.0);
   ui.horizontal_wrapped(|ui|{
    ui.label(egui::RichText::new("대상 PC 포트").size(15.).color(p.body));let old=self.config.target_exe.clone();
    egui::ComboBox::from_id_salt("target-port").width(225.).selected_text(if self.config.target_exe=="fefw.exe"{"fefw-recomp"}else{"ObeliskChamber"}).show_ui(ui,|ui|{
     ui.selectable_value(&mut self.config.target_exe,"fefw.exe".into(),"fefw-recomp");ui.selectable_value(&mut self.config.target_exe,"ObeliskChamber.exe".into(),"ObeliskChamber");
    });if old!=self.config.target_exe{self.stop_all();self.store_config();}
    ui.add_space(8.0);
    if ui.button("세이브 폴더 선택…").clicked(){if let Some(dir)=rfd::FileDialog::new().set_title("현재 게임의 save 또는 000·001 슬롯 폴더 선택").pick_folder(){self.stop_all();self.config.save_folder=Some(dir);self.store_config();}}
    if let Some(root)=self.config.save_folder.clone(){let slots=saves::available_slots(&root);if !slots.is_empty(){
     ui.label(egui::RichText::new("세이브 슬롯").size(15.).color(p.body));let mut choice=root.clone();let selected=slots.iter().find(|(_,path)|path==&root).map(|(n,_)|n.as_str()).unwrap_or("선택 필요");
     egui::ComboBox::from_id_salt("save-slot").width(100.).selected_text(selected).show_ui(ui,|ui|{for(n,path)in &slots{ui.selectable_value(&mut choice,path.clone(),n);}});
     if choice!=root{self.stop_all();self.config.save_folder=Some(choice);self.store_config();}
    }}
   });ui.add_space(8.0);
   let hint=match &self.config.save_folder{Some(dir)=>format!("세이브 위치  {}",dir.display()),None=>"아이템·시간 기능은 현재 플레이하는 세이브 폴더와 슬롯을 선택한 뒤 사용하세요.".into()};
   ui.add(egui::Label::new(egui::RichText::new(hint).size(14.).color(p.muted)).truncate());
  });
  egui::TopBottomPanel::bottom("notice").frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(24,12))).show(ctx,|ui|{
   if let Some((text,tone))=&self.message{ui.label(egui::RichText::new(text).size(14.).color(tone.colour(&p)));}
   else{ui.label(egui::RichText::new("사용 전 세이브 백업 · 맵 이동/로드 전 전체 해제 · 탭을 바꿔도 켜진 기능은 유지됩니다.").size(14.).color(p.muted));}
  });
  egui::TopBottomPanel::top("tabs").frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(24,16))).show(ctx,|ui|{
   ui.horizontal(|ui|{for(i,label)in ["유닛","아이템 · 시간","치트 코드","CT 테이블"].iter().enumerate(){
    let selected=self.tab==i;let b=egui::Button::new(egui::RichText::new(*label).font(theme::semibold(16.)).color(if selected{egui::Color32::WHITE}else{p.body})).fill(if selected{egui::Color32::from_rgb(43,100,184)}else{p.panel_hi}).min_size(egui::vec2(180.,44.));
    if ui.add(b).clicked(){self.tab=i;}
   }});
  });
  egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(24,8))).show(ctx,|ui|{
   egui::ScrollArea::vertical().id_salt(("tab-scroll",self.tab)).auto_shrink([false,false]).show(ui,|ui|{ui.set_max_width(theme::CONTENT_MAX);pages::cheats::show(self,ui);});
  });
 }
}
impl Drop for App{fn drop(&mut self){if let Some(r)=&self.cheats_ui.runner_handle(){r.lock().unwrap().stop=true;}}}

#[cfg(feature="dev-tools")]
fn mock_probe(expected:u32)->Result<(),String>{
 use cheats::Memory;
 let p=cheats::game().ok_or("대상 프로세스를 찾지 못했습니다.")?;
 if p.pid!=expected{return Err("예상한 테스트 프로세스와 PID가 다릅니다. 쓰기를 수행하지 않았습니다.".into());}
 let mut marker=[0u8;8];if !p.read(cheats::HEAP_BASE,&mut marker)||&marker!=b"TRNRMOCK"{return Err("테스트 표식이 없어 쓰기를 수행하지 않았습니다.".into());}
 let at=cheats::HEAP_BASE+0x100;let mut record=[0u8;48];if !p.read(at,&mut record)||!cheats::looks_like_unit(&record){return Err("테스트 유닛을 읽지 못했습니다.".into());}
 let (units,stats)=cheats::scan_units(p.as_ref(),Default::default(),None,None);cheats::write_scan_report(p.pid,&stats)?;if !units.contains(&at){return Err("테스트 유닛 검색 실패".into());}
 let old=record[32..34].to_vec();if !p.write(at+32,&80u16.to_le_bytes()){return Err("쓰기 실패".into());}let mut hp=[0u8;2];let ok=p.read(at+32,&mut hp)&&hp==80u16.to_le_bytes();let restored=p.write(at+32,&old);if !ok||!restored{return Err("쓰기 검증 또는 복원 실패".into());}Ok(())
}

fn main()->eframe::Result{
 let mut config:config::Config=std::fs::read(config::file()).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default();config.theme=theme::Scheme::Xion;if config.migrate_defaults(){let _=config::store(&config);}let _=SETTINGS.set(Mutex::new(config.clone()));
 #[cfg(feature="dev-tools")]
 if let Some(pid)=std::env::args().find_map(|a|a.strip_prefix("--mock-pid=").and_then(|v|v.parse::<u32>().ok())){
  let target=std::env::args().find_map(|a|a.strip_prefix("--mock-target=").map(str::to_string)).unwrap_or_else(||"ObeliskChamber.exe".into());SETTINGS.get().unwrap().lock().unwrap().target_exe=target.clone();let result=mock_probe(pid);let text=match result{Ok(())=>format!("PASS: {target} detection, identity check, guest memory read/write/restore, unit scan"),Err(e)=>format!("FAIL: {e}")};let _=std::fs::write(format!("probe-{target}.txt"),text);return Ok(());
 }
 let opts=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1180.,900.]).with_min_inner_size([980.,720.]),..Default::default()};
 eframe::run_native("FEFW 트레이너 · fefw-recomp / ObeliskChamber",opts,Box::new(move |cc|{cc.egui_ctx.set_theme(egui::Theme::Dark);theme::configure_fonts(&cc.egui_ctx,i18n::Language::English);theme::apply(&cc.egui_ctx,config.theme);Ok(Box::new(App{config,cheats_ui:Default::default(),message:None,pid:None,#[cfg(feature="dev-tools")]preview:std::env::args().any(|s|s=="--preview"),#[cfg(feature="dev-tools")]frames:0,tab:if cfg!(feature="dev-tools"){std::env::args().find_map(|a|a.strip_prefix("--preview-tab=").and_then(|v|v.parse::<usize>().ok())).unwrap_or(0).min(3)}else{0}}))}))
}

#[cfg(test)]mod slot_tests{
 use super::*;
 #[test]fn multiple_slots_require_selection_and_exclude_backups(){
  let dir=std::env::temp_dir().join(format!("fefw-slots-{}",std::process::id()));let account=dir.join("account/0100000000000000706d635257464546");
  for name in ["000","001","001.bak"]{std::fs::create_dir_all(account.join(name)).unwrap();}
  let candidates=saves::available_slots(&dir);assert_eq!(candidates.iter().map(|p|p.0.as_str()).collect::<Vec<_>>(),vec!["000","001"]);assert!(saves::selected_dir(&dir).is_none());
  assert_eq!(saves::selected_dir(&account.join("001")),Some(account.join("001")));
  for name in ["000","001","001.bak"]{std::fs::remove_dir(account.join(name)).unwrap();}std::fs::remove_dir(&account).unwrap();std::fs::remove_dir(dir.join("account")).unwrap();std::fs::remove_dir(dir).unwrap();
 }
}

#[cfg(test)]mod default_target_tests{
 use super::*;
 #[test]fn fresh_and_legacy_settings_use_fefw_by_default(){assert_eq!(config::Config::default().target_exe,"fefw.exe");let mut legacy:config::Config=serde_json::from_str(r#"{"target_exe":"ObeliskChamber.exe","save_folder":"C:/games/save"}"#).unwrap();assert!(legacy.migrate_defaults());assert_eq!(legacy.target_exe,"fefw.exe");assert_eq!(legacy.save_folder,Some(PathBuf::from("C:/games/save")));assert_eq!(legacy.defaults_revision,1);}
 #[test]fn later_explicit_obelisk_selection_is_remembered(){let mut settings=config::Config{target_exe:"ObeliskChamber.exe".into(),..Default::default()};let encoded=serde_json::to_string(&settings).unwrap();settings=serde_json::from_str(&encoded).unwrap();assert!(!settings.migrate_defaults());assert_eq!(settings.target_exe,"ObeliskChamber.exe");}
}
