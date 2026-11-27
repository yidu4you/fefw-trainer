// SPDX-License-Identifier: GPL-3.0-only
// Based on EmblemWeave (c) 2026 XiON, commit c48c9400ba1d445a9e772f6622d23d058a404913.
// Modified by etree, 2026-11. See NOTICE.md for the list of changes.

//! Cheats: Atmosphere cheat codes and Cheat Engine tables, applied to the
//! running game.
//!
//! The engine maps the game's memory at the addresses the game itself uses
//! (main module at 0x71_0000_0000, heap at 0x78_0000_0000), so EmblemWeave
//! reads and writes it from outside the process with ReadProcessMemory and
//! WriteProcessMemory, the way Cheat Engine does.
//!
//! * Atmosphere codes (`[name]` followed by hex words, the dmnt cheat VM) run
//!   about 60 times a second while switched on. Code patches to the main
//!   module's instructions have no effect, because the game's code is compiled
//!   ahead of time; data writes, pointer chains and conditionals work.
//! * Cheat Engine tables (`.CT`): `aobscanregion` scripts find their pattern in
//!   the game's memory (the range in the table belongs to the emulator it was
//!   made for, so the game's own memory is scanned instead), and the entries
//!   below show live values that can be edited or frozen.

use std::collections::{HashMap, HashSet};

pub const MAIN_BASE: u64 = 0x71_0000_0000;
pub const HEAP_BASE: u64 = 0x78_0000_0000;
pub const ALIAS_BASE: u64 = 0x60_0000_0000;
/// The game's memory, scanned for patterns: alias views, the main module,
/// the heap; stacks start at 0x7C_0000_0000.
pub const GUEST_RANGE: (u64, u64) = (0x60_0000_0000, 0x7C_0000_0000);

/// The engine's process name.
pub const GAME_EXE: &str = "fefw.exe";

// ------------------------------------------------------------------ process

pub trait Memory {
    fn read(&self, addr: u64, buf: &mut [u8]) -> bool;
    fn write(&self, addr: u64, data: &[u8]) -> bool;
    /// Committed, readable and writable regions within `[lo, hi)`.
    fn regions(&self, lo: u64, hi: u64) -> Vec<(u64, u64)>;
}

#[cfg(windows)]
pub mod process {
    use super::Memory;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Memory::{VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_READWRITE, PAGE_EXECUTE_READWRITE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
    };

    pub struct Process {
        handle: HANDLE,
        pub pid: u32,
    }

    unsafe impl Send for Process {}
    unsafe impl Sync for Process {}

    impl Drop for Process {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.handle) };
        }
    }

    pub fn find(exe: &str) -> Option<u32> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap as isize == -1 {
                return None;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = None;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    found = Some(e.th32ProcessID);
                    break;
                }
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
            found
        }
    }

    impl Process {
        pub fn open(pid: u32) -> Option<Process> {
            let h = unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION, 0, pid) };
            (!h.is_null()).then_some(Process { handle: h, pid })
        }

        pub fn alive(&self) -> bool {
            let mut code = 0u32;
            unsafe { GetExitCodeProcess(self.handle, &mut code) != 0 && code == 259 }
        }
    }

    impl Memory for Process {
        fn read(&self, addr: u64, buf: &mut [u8]) -> bool {
            let mut n = 0usize;
            unsafe { ReadProcessMemory(self.handle, addr as _, buf.as_mut_ptr() as _, buf.len(), &mut n) != 0 && n == buf.len() }
        }

        fn write(&self, addr: u64, data: &[u8]) -> bool {
            let mut n = 0usize;
            unsafe { WriteProcessMemory(self.handle, addr as _, data.as_ptr() as _, data.len(), &mut n) != 0 && n == data.len() }
        }

        fn regions(&self, lo: u64, hi: u64) -> Vec<(u64, u64)> {
            let mut out = Vec::new();
            let mut a = lo;
            while a < hi {
                let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
                let n = unsafe { VirtualQueryEx(self.handle, a as _, &mut m, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
                if n == 0 {
                    break;
                }
                let (base, size) = (m.BaseAddress as u64, m.RegionSize as u64);
                if size == 0 {
                    break;
                }
                let rw = m.Protect & (PAGE_READWRITE | PAGE_EXECUTE_READWRITE) != 0 && m.Protect & PAGE_GUARD == 0;
                if m.State == MEM_COMMIT && rw {
                    out.push((base.max(lo), (base + size).min(hi)));
                }
                a = base + size;
            }
            out
        }
    }
}

/// The game's memory, read from outside the process, is the Win32 API's job: ReadProcessMemory,
/// WriteProcessMemory and the snapshot that lists processes have no equivalent here. A build for another
/// platform still compiles the launcher and its Cheats page, which then finds no game and writes nothing.
/// The page's promises (codes, tables) are documented as Windows-only in docs/PLATFORMS.md.
#[cfg(not(windows))]
pub mod process {
    use super::Memory;

    pub struct Process {
        pub pid: u32,
    }

    /// No process list on this platform, so no game is found.
    pub fn find(_exe: &str) -> Option<u32> {
        None
    }

    impl Process {
        pub fn open(_pid: u32) -> Option<Process> {
            None
        }

        pub fn alive(&self) -> bool {
            false
        }
    }

    impl Memory for Process {
        fn read(&self, _addr: u64, _buf: &mut [u8]) -> bool {
            false
        }
        fn write(&self, _addr: u64, _data: &[u8]) -> bool {
            false
        }
        fn regions(&self, _lo: u64, _hi: u64) -> Vec<(u64, u64)> {
            Vec::new()
        }
    }
}

/// Find `pattern` (None = wildcard) in readable memory within `[lo, hi)`.
pub fn aob_scan(mem: &dyn Memory, lo: u64, hi: u64, pattern: &[Option<u8>]) -> Option<u64> {
    if pattern.is_empty() {
        return None;
    }
    const CHUNK: u64 = 4 << 20;
    let first = pattern.iter().position(|b| b.is_some())?;
    let key = pattern[first].unwrap();
    let mut buf = Vec::new();
    for (s, e) in mem.regions(lo, hi) {
        let mut a = s;
        while a < e {
            let len = (e - a).min(CHUNK + pattern.len() as u64 - 1);
            buf.resize(len as usize, 0);
            if mem.read(a, &mut buf) {
                let mut i = 0;
                while i + pattern.len() <= buf.len() {
                    match buf[i + first..].iter().position(|&b| b == key) {
                        None => break,
                        Some(k) => i += k,
                    }
                    if i + pattern.len() > buf.len() {
                        break;
                    }
                    if pattern.iter().zip(&buf[i..]).all(|(p, b)| p.is_none_or(|p| p == *b)) {
                        return Some(a + i as u64);
                    }
                    i += 1;
                }
            }
            a += CHUNK;
        }
    }
    None
}

/// Every match for `pattern` in readable memory within `[lo, hi)`, up to
/// `limit`. Used for a value the game keeps in more than one copy, such as the
/// free-time clock; a single hit is not enough when the UI and the schedule
/// each hold a copy.
pub fn aob_scan_all(mem: &dyn Memory, lo: u64, hi: u64, pattern: &[Option<u8>], limit: usize) -> Vec<u64> {
    if pattern.is_empty() || limit == 0 {
        return Vec::new();
    }
    const CHUNK: u64 = 4 << 20;
    let Some(first) = pattern.iter().position(|b| b.is_some()) else {
        return Vec::new();
    };
    let key = pattern[first].unwrap();
    let mut out = Vec::new();
    let mut buf = Vec::new();
    for (s, e) in mem.regions(lo, hi) {
        let mut a = s;
        while a < e {
            let len = (e - a).min(CHUNK + pattern.len() as u64 - 1);
            buf.resize(len as usize, 0);
            if mem.read(a, &mut buf) {
                let mut i = 0usize;
                while i + pattern.len() <= buf.len() {
                    match buf[i + first..].iter().position(|&b| b == key) {
                        None => break,
                        Some(k) => i += k,
                    }
                    if i + pattern.len() > buf.len() {
                        break;
                    }
                    if pattern.iter().zip(&buf[i..]).all(|(p, b)| p.is_none_or(|p| p == *b)) {
                        out.push(a + i as u64);
                        if out.len() >= limit {
                            out.sort_unstable();
                            out.dedup();
                            return out;
                        }
                    }
                    i += 1;
                }
            }
            a += CHUNK;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// `aob_scan` split across the CPU's cores, returning the lowest match.
pub fn aob_scan_parallel(mem: &(dyn Memory + Sync), lo: u64, hi: u64, pattern: &[Option<u8>]) -> Option<u64> {
    const PIECE: u64 = 64 << 20;
    let mut pieces = Vec::new();
    for (s, e) in mem.regions(lo, hi) {
        let mut a = s;
        while a < e {
            let b = (a + PIECE).min(e);
            // Overlap so a match across the boundary is still seen.
            pieces.push((a, (b + pattern.len() as u64).min(e)));
            a = b;
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let best = std::sync::Mutex::new(None::<u64>);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(a, b)) = pieces.get(i) else { return };
                if best.lock().unwrap().is_some_and(|x| x < a) {
                    continue;
                }
                if let Some(found) = aob_scan(&Window(mem, a, b), a, b, pattern) {
                    let mut g = best.lock().unwrap();
                    if g.is_none_or(|x| found < x) {
                        *g = Some(found);
                    }
                }
            });
        }
    });
    best.into_inner().unwrap()
}

// ------------------------------------------------------------ unit records

/// Offsets in a unit's in-memory record, as Cheat Engine tables for this
/// game use them: the record starts with five growth-rate bytes and three
/// zero bytes, then max HP and the eight stats follow as single bytes.
#[allow(dead_code)]
pub mod unit {
    /// The five growth-rate bytes that start every record, then three zeros.
    pub const GROWTH: u64 = 0x00;
    /// Base/gained HP: u16. This is NOT the displayed maximum HP.
    pub const BASE_HP: u64 = 0x08;
    /// The eight other base/gained stats, u16 values two bytes apart: Str, Mag, Dex,
    /// Spd, Lck, Def, Res, Cha. The community tables read them as bytes at
    /// +A, +C, +E, +10, +12, +14, +16 and +18.
    pub const STAT_OFFSETS: [u64; 8] = [0x0A, 0x0C, 0x0E, 0x10, 0x12, 0x14, 0x16, 0x18];
    /// Current HP, a u16.
    pub const HP: u64 = 0x20;
    /// Level, one byte.
    pub const LEVEL: u64 = 0x26;
    /// Experience, a u32: a running total in the thousands, not a 0-99 bar.
    pub const EXP: u64 = 0x2C;
    pub const LEN: usize = 0x30;
    /// The level the game stops raising at.
    pub const MAX_LEVEL: u8 = 40;
    /// The value the community tables use for a maxed stat (the game shows
    /// 200 without complaint), not the 99 of the older tables' small numbers.
    pub const MAX_STAT: u8 = 200;
}

/// Whether `b` (at least `unit::LEN` bytes) looks like a unit record.
///
/// The layout is the one the community Cheat Engine tables for this game use:
/// five growth bytes, three zeros, then max HP and eight stats as single
/// bytes, current HP as a u16, the level, and experience as a u32.
pub fn looks_like_unit(b:&[u8])->bool{
 if b.len()<unit::LEN||b[5..8]!=[0,0,0]||b[..5].iter().any(|&g|g==0||g>100||g%5!=0){return false;}
 // +08..+18 contain nine base/gained stat values, not the displayed maximum HP.
 if std::iter::once(unit::BASE_HP).chain(unit::STAT_OFFSETS).any(|o|u16::from_le_bytes([b[o as usize],b[o as usize+1]])>255){return false;}
 let hp=u16::from_le_bytes([b[32],b[33]]);let level=b[38];let exp=u32::from_le_bytes(b[44..48].try_into().unwrap());
 hp<=999&&(1..=60).contains(&level)&&exp<10_000_000
}

/// Every unit record in the game's memory, lowest address first.
///
/// Configuration for unit scanning.
#[derive(Debug, Clone, Copy)]
pub struct ScanUnitsConfig {
    /// Maximum time to spend scanning (seconds).
    pub timeout_secs: f64,
    /// Maximum committed memory to scan in fallback mode (bytes).
    /// Default: unlimited; cancellation and the time limit still apply.
    pub max_fallback_bytes: u64,
    /// Thread priority hint: "low", "normal", "high".
    pub thread_priority: &'static str,
    /// Maximum number of threads to use (0 = auto).
    pub max_threads: usize,
    pub reference_hp:u16,
    pub reference_level:u8,
}

impl Default for ScanUnitsConfig {
    fn default() -> Self {
        Self {
            timeout_secs: 120.0,
            max_fallback_bytes: u64::MAX,
            thread_priority: "low",
            max_threads: 0,
            reference_hp:0,reference_level:0,
        }
    }
}

/// Cancellation token for long-running scans.
#[derive(Debug, Default)]
pub struct ScanCancelToken {
    cancelled: std::sync::atomic::AtomicBool,
}

impl ScanCancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }
}


/// Bounded field snapshots allow comparison with visible in-game values.
#[derive(Debug,Clone,Copy)]
pub struct LayoutSample{pub address:u64,pub bytes:[u8;96],pub len:usize,pub rank:u8,pub reference_score:u8,pub phase:&'static str}
impl Default for LayoutSample{fn default()->Self{Self{address:0,bytes:[0;96],len:0,rank:255,reference_score:0,phase:""}}}
fn keep_sample(samples:&mut Vec<LayoutSample>,sample:LayoutSample){
 if samples.iter().any(|s|s.address==sample.address){return;}
 samples.push(sample);samples.sort_by_key(|s|(std::cmp::Reverse(s.reference_score),s.rank,s.address));samples.truncate(16);
}
fn merge_samples(state:&mut ScanProgress,phase:&'static str,samples:Vec<LayoutSample>){
 if samples.is_empty(){return;}let mut all=state.samples[..state.sample_count].to_vec();
 for mut s in samples{s.phase=phase;keep_sample(&mut all,s);}
 state.sample_count=all.len();state.samples[..all.len()].copy_from_slice(&all);
}
/// Scan telemetry includes at most sixteen bounded numeric game-data samples.
#[derive(Debug,Clone,Copy,Default)]
pub struct ScanProgress {
 pub total_pieces:usize,pub completed_pieces:usize,pub units_found:usize,pub elapsed_secs:f64,
 pub cancelled:bool,pub timed_out:bool,pub budget_limited:bool,
 pub planned_bytes:u64,pub scanned_bytes:u64,pub unreadable_bytes:u64,pub failed_reads:u64,
 pub signature_candidates:u64,pub rejected_hp:u64,pub rejected_level:u64,pub rejected_exp:u64,pub rejected_stats:u64,
 pub phase:&'static str,
 pub heap_scanned:u64,pub guest_scanned:u64,pub host_scanned:u64,
 pub sample_count:usize,pub samples:[LayoutSample;16],
 pub reference_hp:u16,pub reference_level:u8,
}
const SCAN_CHUNK:u64=1<<20;
#[derive(Clone,Copy)]struct ScanPiece{start:u64,owner_end:u64,read_end:u64}
fn scan_plan(mem:&dyn Memory,ranges:&[(u64,u64)],cap:Option<u64>)->(Vec<ScanPiece>,u64,bool){
 let mut jobs=Vec::new();let mut bytes=0u64;let mut limited=false;
 for &(lo,hi) in ranges { for(s,e) in mem.regions(lo,hi){let mut at=s.max(lo);let end=e.min(hi);if at>=end{continue;}
  let remaining=cap.map(|c|c.saturating_sub(bytes)).unwrap_or(u64::MAX);let owned_end=end.min(at.saturating_add(remaining));if owned_end<end{limited=true;}
  while at<owned_end{let next=(at+SCAN_CHUNK).min(owned_end);jobs.push(ScanPiece{start:at,owner_end:next,read_end:(next+unit::LEN as u64-1).min(end)});bytes+=next-at;at=next;}
 }}(jobs,bytes,limited)
}
#[derive(Default)]struct Batch{units:Vec<u64>,scanned:u64,unreadable:u64,failures:u64,signatures:u64,bad_hp:u64,bad_level:u64,bad_exp:u64,bad_stats:u64,samples:Vec<LayoutSample>}
fn inspect_chunk(data:&[u8],address:u64,owned:usize,stop:Option<&ScanCancelToken>,deadline:std::time::Instant,config:ScanUnitsConfig,batch:&mut Batch){
 // Records can be packed, so examine every byte. Keep the original validation criteria.
 let end=owned.min(data.len().saturating_sub(unit::LEN-1));
 for o in 0..end{
  if o&0x3fff==0&&(stop.is_some_and(|c|c.is_cancelled())||std::time::Instant::now()>=deadline){return;}
  let first=data[o];if first==0||first>100||first%5!=0||data[o+5..o+8]!=[0,0,0]{continue;}
  let b=&data[o..o+unit::LEN];if b[..5].iter().any(|&g|g==0||g>100||g%5!=0){continue;}
  batch.signatures+=1;
  let hp=u16::from_le_bytes([b[32],b[33]]);let level=b[38];let exp=u32::from_le_bytes(b[44..48].try_into().unwrap());
  let stats_ok=std::iter::once(unit::BASE_HP).chain(unit::STAT_OFFSETS).all(|o|u16::from_le_bytes([b[o as usize],b[o as usize+1]])<=255);
  let rank=if !stats_ok{4}else if hp>999{3}else if !(1..=60).contains(&level){2}else if exp>=10_000_000{1}else{0};
  let mut sample=LayoutSample{address:address+o as u64,rank,..Default::default()};sample.len=(data.len()-o).min(96);sample.bytes[..sample.len].copy_from_slice(&data[o..o+sample.len]);
  let neighborhood=&sample.bytes[..sample.len];
  if config.reference_hp>0{if neighborhood.windows(2).any(|w|w==config.reference_hp.to_le_bytes()){sample.reference_score+=4;}else if config.reference_hp<=255&&neighborhood.contains(&(config.reference_hp as u8)){sample.reference_score+=1;}}
  if config.reference_level>0&&neighborhood.contains(&config.reference_level){sample.reference_score+=2;}
  keep_sample(&mut batch.samples,sample);
  if !stats_ok{batch.bad_stats+=1;continue;}
  if hp>999{batch.bad_hp+=1;continue;}
  if !(1..=60).contains(&level){batch.bad_level+=1;continue;}
  if exp>=10_000_000{batch.bad_exp+=1;continue;}
  batch.units.push(address+o as u64);
 }
}
fn scan_piece(mem:&dyn Memory,j:ScanPiece,stop:Option<&ScanCancelToken>,deadline:std::time::Instant,config:ScanUnitsConfig)->Batch{
 let mut b=Batch::default();let mut data=vec![0u8;(j.read_end-j.start)as usize];
 if mem.read(j.start,&mut data){b.scanned+=j.owner_end-j.start;inspect_chunk(&data,j.start,(j.owner_end-j.start)as usize,stop,deadline,config,&mut b);return b;}
 b.failures+=1;
 // A single changing/unreadable page must not hide a whole megabyte.
 let mut at=j.start;
 while at<j.owner_end{
  if stop.is_some_and(|c|c.is_cancelled())||std::time::Instant::now()>=deadline{break;}
  let next=(at+4096).min(j.owner_end);let want=(next+unit::LEN as u64-1).min(j.read_end);data.resize((want-at)as usize,0);
  if !mem.read(at,&mut data){b.failures+=1;data.resize((next-at)as usize,0);if !mem.read(at,&mut data){b.failures+=1;b.unreadable+=next-at;at=next;continue;}}
  b.scanned+=next-at;inspect_chunk(&data,at,(next-at)as usize,stop,deadline,config,&mut b);at=next;
 }b
}
fn scan_phase(mem:&(dyn Memory+Sync),ranges:&[(u64,u64)],cap:Option<u64>,label:&'static str,config:ScanUnitsConfig,stop:Option<&ScanCancelToken>,deadline:std::time::Instant,start:std::time::Instant,progress:Option<&std::sync::Mutex<ScanProgress>>,state:&mut ScanProgress)->Vec<u64>{
 let(jobs,bytes,limited)=scan_plan(mem,ranges,cap);state.total_pieces+=jobs.len();state.planned_bytes+=bytes;state.budget_limited|=limited;state.phase=label;
 if let Some(p)=progress{*p.lock().unwrap()=*state;}
 let shared=std::sync::Mutex::new((*state,Vec::new()));let next=std::sync::atomic::AtomicUsize::new(0);
 let threads=if config.max_threads==0{std::thread::available_parallelism().map(|n|n.get()).unwrap_or(4)}else{config.max_threads}.clamp(1,8);
 std::thread::scope(|scope|{for _ in 0..threads{let shared=&shared;let jobs=&jobs;let next=&next;scope.spawn(move||{
  #[cfg(windows)]unsafe{use windows_sys::Win32::System::Threading::{GetCurrentThread,SetThreadPriority,THREAD_PRIORITY_BELOW_NORMAL};SetThreadPriority(GetCurrentThread(),THREAD_PRIORITY_BELOW_NORMAL);}
  loop{
   if stop.is_some_and(|c|c.is_cancelled())||std::time::Instant::now()>=deadline{break;}
   let i=next.fetch_add(1,std::sync::atomic::Ordering::Relaxed);let Some(&job)=jobs.get(i)else{break;};let b=scan_piece(mem,job,stop,deadline,config);
   let mut s=shared.lock().unwrap();s.0.completed_pieces+=1;s.0.scanned_bytes+=b.scanned;s.0.unreadable_bytes+=b.unreadable;s.0.failed_reads+=b.failures;
   match label{"게임 힙"=>s.0.heap_scanned+=b.scanned,"게임의 다른 메모리"=>s.0.guest_scanned+=b.scanned,_=>s.0.host_scanned+=b.scanned};merge_samples(&mut s.0,label,b.samples);
   s.0.signature_candidates+=b.signatures;s.0.rejected_hp+=b.bad_hp;s.0.rejected_level+=b.bad_level;s.0.rejected_exp+=b.bad_exp;s.0.rejected_stats+=b.bad_stats;s.1.extend(b.units);s.0.units_found=s.1.len();s.0.elapsed_secs=start.elapsed().as_secs_f64();
   if let Some(p)=progress{*p.lock().unwrap()=s.0;}
  }
 });}});
 let(s,mut units)=shared.into_inner().unwrap();*state=s;units.sort_unstable();units.dedup();units
}
pub fn scan_units(mem:&(dyn Memory+Sync),config:ScanUnitsConfig,cancel:Option<&ScanCancelToken>,progress:Option<&std::sync::Mutex<ScanProgress>>)->(Vec<u64>,ScanProgress){
 let start=std::time::Instant::now();let deadline=start+std::time::Duration::from_secs_f64(config.timeout_secs.max(0.001));let mut state=ScanProgress{reference_hp:config.reference_hp,reference_level:config.reference_level,..Default::default()};
 // Scan the heap first; host fallback is unlimited by default and remains cancellable.
 let mut units=scan_phase(mem,&[(HEAP_BASE,HEAP_BASE+0x300000000)],None,"게임 힙",config,cancel,deadline,start,progress,&mut state);
 if units.is_empty()&&!cancel.is_some_and(|c|c.is_cancelled())&&std::time::Instant::now()<deadline{
  units=scan_phase(mem,&[(MAIN_BASE,HEAP_BASE),(GUEST_RANGE.0,MAIN_BASE),(HEAP_BASE+0x300000000,GUEST_RANGE.1)],None,"게임의 다른 메모리",config,cancel,deadline,start,progress,&mut state);
 }
 if units.is_empty()&&!cancel.is_some_and(|c|c.is_cancelled())&&std::time::Instant::now()<deadline{
  units=scan_phase(mem,&[(0x10000,GUEST_RANGE.0),(GUEST_RANGE.1,0x7fff_ffff_ffff)],if config.max_fallback_bytes==u64::MAX{None}else{Some(config.max_fallback_bytes)},"호스트 메모리",config,cancel,deadline,start,progress,&mut state);
 }
 units.sort_unstable();units.dedup();state.units_found=units.len();state.elapsed_secs=start.elapsed().as_secs_f64();state.cancelled=cancel.is_some_and(|c|c.is_cancelled());state.timed_out=std::time::Instant::now()>=deadline;
 if let Some(p)=progress{*p.lock().unwrap()=state;}(units,state)
}
pub fn write_scan_report(pid:u32,p:&ScanProgress)->Result<std::path::PathBuf,String>{
 let dir=crate::engine::run_dir().ok_or("트레이너 경로를 찾지 못했습니다.")?.join("diagnostics");std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;let path=dir.join("unit-scan-last.txt");
 let mut report=format!("FEFW Trainer 0.0.1 - unit scan diagnostics\nTarget: {}\nPID: {pid}\nPhase: {}\nElapsed seconds: {:.3}\nCancelled: {}\nTimed out: {}\nHost byte cap reached: {}\nPlanned bytes: {}\nSuccessfully read bytes: {}\nUnreadable bytes after retries: {}\nRead failures (including recovered): {}\nChunks completed: {}/{}\nGrowth signatures: {}\nRejected HP: {}\nRejected level: {}\nRejected experience: {}\nValidated candidates: {}\nAlignment: every byte\nHeap first: yes\nGuest heap byte cap: none\nValidation: base/gained stats are separate from displayed max HP; bounded numeric samples follow\n",crate::config::Config::target_exe(),p.phase,p.elapsed_secs,p.cancelled,p.timed_out,p.budget_limited,p.planned_bytes,p.scanned_bytes,p.unreadable_bytes,p.failed_reads,p.completed_pieces,p.total_pieces,p.signature_candidates,p.rejected_hp,p.rejected_level,p.rejected_exp,p.units_found);
 report.push_str(&format!("Rejected base stat layout: {}\n",p.rejected_stats));
 report.push_str(&format!("Heap read bytes: {}\nOther guest read bytes: {}\nHost read bytes: {}\nHost default cap: none\n\nBounded numeric neighborhoods (at most 16 candidates x 96 bytes; not confirmed units):\n",p.heap_scanned,p.guest_scanned,p.host_scanned));
 report.push_str(&format!("Reference HP (role unconfirmed): {}\nReference level: {}\nReference values rank diagnostics and display order; they do not validate a unit.\n",p.reference_hp,p.reference_level));
 for (i,s) in p.samples[..p.sample_count].iter().enumerate(){let b=&s.bytes;let reason=match s.rank{0=>"validated",1=>"experience rejected",2=>"level rejected",4=>"base stats rejected",_=>"HP rejected"};
  report.push_str(&format!("\nSample {} address={:#x} phase={} result={} reference_score={}\nGrowth={:?}; Base/gained HP(u16 +08)={}; HP(u16 +20)={}; Level(u8 +26)={}; EXP(u32 +2c)={}\n",i+1,s.address,s.phase,reason,s.reference_score,&b[..5],u16::from_le_bytes([b[8],b[9]]),u16::from_le_bytes([b[32],b[33]]),b[38],u32::from_le_bytes(b[44..48].try_into().unwrap())));
  report.push_str("Offset:u8-values\n");for(o,line)in b[..s.len].chunks(16).enumerate(){report.push_str(&format!("+{:02x}: {:?}\n",o*16,line));}
  report.push_str("Offset:u16-values\n");for(o,line)in b[..s.len/2*2].chunks(16).enumerate(){let words:Vec<u16>=line.chunks_exact(2).map(|w|u16::from_le_bytes([w[0],w[1]])).collect();report.push_str(&format!("+{:02x}: {:?}\n",o*16,words));}
 }
 std::fs::write(&path,report).map_err(|e|e.to_string())?;Ok(path)
}

/// Where one convoy row's quantity, tag and item id sit in the live process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveConvoySlot {
    pub qty_at: u64,
    pub tag_at: u64,
    pub item_at: u64,
}

/// A live convoy watch. `last_qty` and `last_item` are the previous tick's
/// values; the thread compares against them so only a gain is multiplied, not
/// the whole stack on every frame.
#[derive(Debug, Clone)]
pub struct ItemMultiplier {
    pub base: u64,
    /// Bytes from `base` through the last row's item id, read once per tick.
    pub span: usize,
    pub factor: u32,
    pub slots: Vec<LiveConvoySlot>,
    pub last_qty: Vec<u16>,
    pub last_item: Vec<u32>,
    /// ReWeaver's `item_stack.json`: items that take a slot of their own
    /// (weapons, tomes, staves, shields, anything with uses). Their quantity
    /// is always 1, and the multiplier must never touch them.
    pub single: HashSet<u32>,
}

/// Items ReWeaver measured as one-per-slot gear. The list is bundled because
/// the launcher cannot assume the player's RomFS is available while the game
/// is running; it was generated from `Item.bin`, `Item_P0.bin` and
/// `Item_P1.bin` by ReWeaver's `build_item_stack.py`.
fn single_item_ids() -> HashSet<u32> {
    include_str!("../data/item_stack.txt")
        .lines()
        .filter_map(|line| {
            let id = line.trim();
            if id.is_empty() || id.starts_with('#') {
                return None;
            }
            u32::from_str_radix(id.trim_start_matches("0x"), 16).ok()
        })
        .collect()
}

/// The current free-time clock held at every live copy, so the six-hour turn
/// boundaries do not pass while the cheat is on.
#[derive(Debug, Clone)]
pub struct ClockFreeze {
    pub addresses: Vec<u64>,
    pub value: Vec<u8>,
}

/// One piece of a memory, as its only region.
struct Window<'a>(&'a (dyn Memory + Sync), u64, u64);

impl Memory for Window<'_> {
    fn read(&self, a: u64, b: &mut [u8]) -> bool {
        self.0.read(a, b)
    }
    fn write(&self, a: u64, d: &[u8]) -> bool {
        self.0.write(a, d)
    }
    fn regions(&self, lo: u64, hi: u64) -> Vec<(u64, u64)> {
        let (s, e) = (self.1.max(lo), self.2.min(hi));
        if s < e { vec![(s, e)] } else { vec![] }
    }
}

pub fn parse_aob(s: &str) -> Option<Vec<Option<u8>>> {
    let compact: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let toks: Vec<String> = if compact.contains(' ') {
        compact.split(' ').map(String::from).collect()
    } else {
        compact.as_bytes().chunks(2).map(|c| String::from_utf8_lossy(c).into_owned()).collect()
    };
    toks.iter()
        .map(|t| if t.chars().all(|c| c == '?' || c == '*') { Some(None) } else { u8::from_str_radix(t, 16).ok().map(Some) })
        .collect()
}

// -------------------------------------------------------- Cheat Engine tables

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarType {
    Byte,
    Bytes2,
    Bytes4,
    Bytes8,
    Float,
    Double,
}

impl VarType {
    pub fn parse(s: &str) -> Option<VarType> {
        Some(match s.trim() {
            "Byte" => VarType::Byte,
            "2 Bytes" => VarType::Bytes2,
            "4 Bytes" => VarType::Bytes4,
            "8 Bytes" => VarType::Bytes8,
            "Float" => VarType::Float,
            "Double" => VarType::Double,
            _ => return None,
        })
    }

    pub fn size(self) -> usize {
        match self {
            VarType::Byte => 1,
            VarType::Bytes2 => 2,
            VarType::Bytes4 | VarType::Float => 4,
            VarType::Bytes8 | VarType::Double => 8,
        }
    }

    pub fn format(self, b: &[u8], signed: bool) -> String {
        let mut w = [0u8; 8];
        w[..self.size()].copy_from_slice(&b[..self.size()]);
        let u = u64::from_le_bytes(w);
        match self {
            VarType::Float => format!("{}", f32::from_bits(u as u32)),
            VarType::Double => format!("{}", f64::from_bits(u)),
            _ if signed => {
                let bits = self.size() * 8;
                format!("{}", ((u << (64 - bits)) as i64) >> (64 - bits))
            }
            _ => format!("{u}"),
        }
    }

    pub fn encode(self, text: &str) -> Option<Vec<u8>> {
        let t = text.trim();
        let b = match self {
            VarType::Float => t.parse::<f32>().ok()?.to_le_bytes().to_vec(),
            VarType::Double => t.parse::<f64>().ok()?.to_le_bytes().to_vec(),
            _ => {
                let v: i128 = if let Some(h) = t.strip_prefix("0x") { i128::from_str_radix(h, 16).ok()? } else { t.parse().ok()? };
                (v as u64).to_le_bytes()[..self.size()].to_vec()
            }
        };
        Some(b)
    }
}

/// An `aobscanregion(name, from, to, bytes)` from an entry's script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AobScan {
    pub symbol: String,
    pub pattern: Vec<Option<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub description: String,
    pub var: Option<VarType>,
    pub address: String,
    pub signed: bool,
    pub group: bool,
    pub scans: Vec<AobScan>,
    /// The script uses something other than `aobscan*`/`registersymbol`
    /// (code injection), which EmblemWeave cannot run.
    pub unsupported_script: bool,
    pub children: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: String,
    pub entries: Vec<Entry>,
}

fn parse_scans(script: &str) -> (Vec<AobScan>, bool) {
    let enable = script.split("[DISABLE]").next().unwrap_or(script);
    let mut scans = Vec::new();
    let mut unsupported = false;
    for line in enable.lines() {
        let l = line.split("//").next().unwrap_or("").trim();
        let lower = l.to_ascii_lowercase();
        if l.is_empty() || lower.starts_with("[enable]") || lower.starts_with("registersymbol") || lower.starts_with("{") {
            continue;
        }
        if let Some(args) = lower.strip_prefix("aobscanregion(").or_else(|| lower.strip_prefix("aobscan(")).or_else(|| lower.strip_prefix("aobscanmodule(")) {
            let region = lower.starts_with("aobscanregion") || lower.starts_with("aobscanmodule");
            let original = &l[l.len() - args.len()..];
            let inner = original.trim_end_matches(')');
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            let (sym, bytes) = match (region, parts.as_slice()) {
                (true, [s, _, _, b, ..]) if lower.starts_with("aobscanregion") => (s, b),
                (true, [s, _, b, ..]) => (s, b),
                (false, [s, b, ..]) => (s, b),
                _ => {
                    unsupported = true;
                    continue;
                }
            };
            match parse_aob(bytes) {
                Some(pattern) => scans.push(AobScan { symbol: sym.to_string(), pattern }),
                None => unsupported = true,
            }
        } else {
            unsupported = true;
        }
    }
    (scans, unsupported)
}

fn parse_entry(n: roxmltree::Node) -> Entry {
    let text = |tag: &str| n.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).unwrap_or("").to_string();
    let vt = text("VariableType");
    let (scans, unsupported) = if vt == "Auto Assembler Script" { parse_scans(&text("AssemblerScript")) } else { (Vec::new(), false) };
    let children = n
        .children()
        .find(|c| c.has_tag_name("CheatEntries"))
        .map(|c| c.children().filter(|e| e.has_tag_name("CheatEntry")).map(parse_entry).collect())
        .unwrap_or_default();
    Entry {
        id: text("ID"),
        description: text("Description").trim().trim_matches('"').to_string(),
        var: VarType::parse(&vt),
        address: text("Address").trim().to_string(),
        signed: text("ShowAsSigned").trim() == "1",
        group: text("GroupHeader").trim() == "1",
        scans,
        unsupported_script: unsupported,
        children,
    }
}

pub fn parse_table(name: &str, xml: &str) -> Result<Table, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("CT 테이블을 해석하지 못했습니다: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("CheatTable") {
        return Err("CT 테이블 형식이 아닙니다. <CheatTable> 항목이 없습니다.".into());
    }
    let entries = root
        .children()
        .find(|c| c.has_tag_name("CheatEntries"))
        .map(|c| c.children().filter(|e| e.has_tag_name("CheatEntry")).map(parse_entry).collect())
        .unwrap_or_default();
    Ok(Table { name: name.to_string(), entries })
}

/// Resolve a CE address: `symbol`, `symbol+44`, `+26+6` (relative to the
/// parent), `7800001000`. Terms are hex; symbols are matched ignoring case.
pub fn resolve(expr: &str, parent: Option<u64>, symbols: &HashMap<String, u64>) -> Option<u64> {
    let e: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    if e.is_empty() {
        return None;
    }
    let relative = e.starts_with('+') || e.starts_with('-');
    let mut total: i128 = if relative { parent? as i128 } else { 0 };
    let mut sign = 1i128;
    let mut term = String::new();
    let flush = |term: &mut String, sign: i128, total: &mut i128| -> Option<()> {
        if term.is_empty() {
            return Some(());
        }
        let v = match u64::from_str_radix(term.trim_start_matches("0x"), 16) {
            Ok(v) => v,
            Err(_) => *symbols.get(&term.to_ascii_lowercase())?,
        };
        *total += sign * v as i128;
        term.clear();
        Some(())
    };
    for c in e.chars() {
        match c {
            '+' | '-' => {
                flush(&mut term, sign, &mut total)?;
                sign = if c == '+' { 1 } else { -1 };
            }
            _ => term.push(c),
        }
    }
    flush(&mut term, sign, &mut total)?;
    (total >= 0).then_some(total as u64)
}

// ------------------------------------------------------ Atmosphere cheat VM

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    pub name: String,
    pub master: bool,
    pub words: Vec<u32>,
}

/// Parse an Atmosphere cheat file: `[name]` or `{master}` headers, each
/// followed by hex words.
pub fn parse_codes(text: &str) -> Result<Vec<Code>, String> {
    let mut out: Vec<Code> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("//") || l.starts_with('#') {
            continue;
        }
        if let Some(name) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            out.push(Code { name: name.trim().to_string(), master: false, words: Vec::new() });
            continue;
        }
        if let Some(name) = l.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
            out.push(Code { name: name.trim().to_string(), master: true, words: Vec::new() });
            continue;
        }
        let Some(cur) = out.last_mut() else {
            return Err(format!("{}번째 줄: 코드 앞에 [이름]이 필요합니다.", n + 1));
        };
        for w in l.split_whitespace() {
            cur.words.push(u32::from_str_radix(w, 16).map_err(|_| format!("{}번째 줄: {w:?}은(는) 올바른 16진수 코드가 아닙니다.", n + 1))?);
        }
    }
    Ok(out.into_iter().filter(|c| !c.words.is_empty() || c.master).collect())
}

/// The game's Switch buttons in the bit order cheats use.
pub mod keys {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LSTICK: u32 = 1 << 4;
    pub const RSTICK: u32 = 1 << 5;
    pub const L: u32 = 1 << 6;
    pub const R: u32 = 1 << 7;
    pub const ZL: u32 = 1 << 8;
    pub const ZR: u32 = 1 << 9;
    pub const PLUS: u32 = 1 << 10;
    pub const MINUS: u32 = 1 << 11;
    pub const LEFT: u32 = 1 << 12;
    pub const UP: u32 = 1 << 13;
    pub const RIGHT: u32 = 1 << 14;
    pub const DOWN: u32 = 1 << 15;
}

/// Buttons held on the first Xbox-style controller, as Switch buttons by
/// position (the east face button is A).
/// The keys held down, for codes that test buttons: read through the Win32 API, so off Windows this is 0
/// and a code that tests a button sees it up.
#[cfg(not(windows))]
pub fn held_keys() -> u32 {
    0
}

#[cfg(windows)]
pub fn held_keys() -> u32 {
    use windows_sys::Win32::UI::Input::XboxController::*;
    let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
    if unsafe { XInputGetState(0, &mut st) } != 0 {
        return 0;
    }
    let g = st.Gamepad;
    let b = g.wButtons;
    let map = [
        (XINPUT_GAMEPAD_B, keys::A),
        (XINPUT_GAMEPAD_A, keys::B),
        (XINPUT_GAMEPAD_Y, keys::X),
        (XINPUT_GAMEPAD_X, keys::Y),
        (XINPUT_GAMEPAD_LEFT_THUMB, keys::LSTICK),
        (XINPUT_GAMEPAD_RIGHT_THUMB, keys::RSTICK),
        (XINPUT_GAMEPAD_LEFT_SHOULDER, keys::L),
        (XINPUT_GAMEPAD_RIGHT_SHOULDER, keys::R),
        (XINPUT_GAMEPAD_START, keys::PLUS),
        (XINPUT_GAMEPAD_BACK, keys::MINUS),
        (XINPUT_GAMEPAD_DPAD_LEFT, keys::LEFT),
        (XINPUT_GAMEPAD_DPAD_UP, keys::UP),
        (XINPUT_GAMEPAD_DPAD_RIGHT, keys::RIGHT),
        (XINPUT_GAMEPAD_DPAD_DOWN, keys::DOWN),
    ];
    let mut k = map.iter().filter(|(x, _)| b & *x != 0).fold(0, |a, (_, s)| a | s);
    if g.bLeftTrigger > 128 {
        k |= keys::ZL;
    }
    if g.bRightTrigger > 128 {
        k |= keys::ZR;
    }
    k
}

/// Registers that persist between runs, as in Atmosphere.
#[derive(Debug, Clone)]
pub struct VmState {
    pub regs: [u64; 16],
    pub saved: [u64; 16],
    pub statics: [u64; 128],
}

impl Default for VmState {
    fn default() -> Self {
        VmState { regs: [0; 16], saved: [0; 16], statics: [0; 128] }
    }
}

fn mem_base(m: u32) -> u64 {
    match m {
        0 => MAIN_BASE,
        1 => HEAP_BASE,
        2 => ALIAS_BASE,
        _ => MAIN_BASE,
    }
}

fn mask(width: u32) -> u64 {
    if width >= 8 { u64::MAX } else { (1u64 << (width * 8)) - 1 }
}

fn rd(mem: &dyn Memory, a: u64, w: u32) -> u64 {
    let mut b = [0u8; 8];
    let w = (w as usize).clamp(1, 8);
    if !mem.read(a, &mut b[..w]) {
        return 0;
    }
    u64::from_le_bytes(b)
}

fn wr(mem: &dyn Memory, a: u64, w: u32, v: u64) {
    let w = (w as usize).clamp(1, 8);
    mem.write(a, &v.to_le_bytes()[..w]);
}

fn cmp(c: u32, a: u64, b: u64) -> bool {
    match c {
        1 => a > b,
        2 => a >= b,
        3 => a < b,
        4 => a <= b,
        5 => a == b,
        6 => a != b,
        _ => false,
    }
}

fn nib(w: u32, i: u32) -> u32 {
    (w >> (28 - 4 * i)) & 0xF
}

/// Decoded opcode with its length in words.
fn op_len(words: &[u32], i: usize) -> usize {
    let w = words[i];
    let t = nib(w, 0);
    let width = nib(w, 1);
    match t {
        0 | 1 => if width == 8 { 4 } else { 3 },
        2 => 1,
        3 => if nib(w, 1) == 0 { 2 } else { 1 },
        4 => 3,
        5 => 2,
        6 => 3,
        7 => 2,
        8 => 1,
        9 => {
            if nib(w, 5) == 1 { if width == 8 { 3 } else { 2 } } else { 1 }
        }
        0xA => {
            let o = nib(w, 5);
            if o == 2 || o == 4 || o == 5 { 2 } else { 1 }
        }
        0xC => match nib(w, 1) {
            0 => match nib(w, 5) {
                0 | 2 => 2,
                4 => if nib(w, 2) == 8 { 3 } else { 2 },
                _ => 1,
            },
            _ => 1,
        },
        _ => 1,
    }
}

/// Skip from just after a false conditional at `i` to the instruction after
/// its matching end (or just after its else). Returns the new index.
fn skip_block(words: &[u32], mut i: usize, stop_at_else: bool) -> usize {
    let mut depth = 0;
    while i < words.len() {
        let w = words[i];
        let t = nib(w, 0);
        let n = op_len(words, i);
        if t == 1 || t == 8 || (t == 0xC && nib(w, 1) == 0) {
            depth += 1;
        } else if t == 2 {
            if depth == 0 {
                if nib(w, 1) == 0 || stop_at_else {
                    return i + 1;
                }
            } else if nib(w, 1) == 0 {
                depth -= 1;
            }
        }
        i += n;
    }
    i
}

/// Run one cheat's opcodes once.
pub fn run(words: &[u32], st: &mut VmState, mem: &dyn Memory, keys_held: u32) {
    let mut i = 0;
    let mut loops: Vec<(usize, usize)> = Vec::new(); // (start index, register)
    let mut guard = 0u32;
    let w = |i: usize| words.get(i).copied().unwrap_or(0);
    let addr40 = |hi: u32, lo: u32| ((hi as u64 & 0xFF) << 32) | lo as u64;
    while i < words.len() {
        guard += 1;
        if guard > 1_000_000 {
            return;
        }
        let op = words[i];
        let t = nib(op, 0);
        let width = nib(op, 1);
        let n = op_len(words, i);
        match t {
            0 => {
                let (m, r) = (nib(op, 2), nib(op, 3) as usize);
                let a = mem_base(m).wrapping_add(st.regs[r]).wrapping_add(addr40(op, w(i + 1)));
                let v = if width == 8 { ((w(i + 3) as u64) << 32) | w(i + 2) as u64 } else { w(i + 2) as u64 };
                wr(mem, a, width, v);
            }
            1 => {
                let (m, c) = (nib(op, 2), nib(op, 3));
                let a = mem_base(m).wrapping_add(addr40(op, w(i + 1)));
                let v = if width == 8 { ((w(i + 3) as u64) << 32) | w(i + 2) as u64 } else { w(i + 2) as u64 };
                if !cmp(c, rd(mem, a, width) & mask(width), v) {
                    i = skip_block(words, i + n, true);
                    continue;
                }
            }
            2 => {
                if nib(op, 1) == 1 {
                    // Reached an else while the branch ran: skip to the end.
                    i = skip_block(words, i + 1, false);
                    continue;
                }
            }
            3 => {
                let r = nib(op, 3) as usize;
                if nib(op, 1) == 0 {
                    st.regs[r] = w(i + 1) as u64;
                    loops.push((i + n, r));
                } else if let Some(&(start, lr)) = loops.last() {
                    if st.regs[lr] > 1 {
                        st.regs[lr] -= 1;
                        i = start;
                        continue;
                    }
                    st.regs[lr] = 0;
                    loops.pop();
                }
            }
            4 => {
                st.regs[nib(op, 3) as usize] = ((w(i + 1) as u64) << 32) | w(i + 2) as u64;
            }
            5 => {
                let (m, r, mode) = (nib(op, 2), nib(op, 3) as usize, nib(op, 4));
                let off = addr40(op, w(i + 1));
                let a = match mode {
                    1 => st.regs[r].wrapping_add(off),
                    2 => mem_base(m).wrapping_add(st.regs[r]).wrapping_add(off),
                    _ => mem_base(m).wrapping_add(off),
                };
                st.regs[r] = rd(mem, a, width) & mask(width);
            }
            6 => {
                let (r, inc, use_off, ro) = (nib(op, 3) as usize, nib(op, 4), nib(op, 5), nib(op, 6) as usize);
                let v = ((w(i + 1) as u64) << 32) | w(i + 2) as u64;
                let a = st.regs[r].wrapping_add(if use_off != 0 { st.regs[ro] } else { 0 });
                wr(mem, a, width, v);
                if inc != 0 {
                    st.regs[r] = st.regs[r].wrapping_add(width as u64);
                }
            }
            7 => {
                let (r, c) = (nib(op, 3) as usize, nib(op, 4));
                let v = w(i + 1) as u64;
                let x = st.regs[r];
                st.regs[r] = match c {
                    0 => x.wrapping_add(v),
                    1 => x.wrapping_sub(v),
                    2 => x.wrapping_mul(v),
                    3 => x.wrapping_shl(v as u32),
                    4 => x.wrapping_shr(v as u32),
                    _ => x,
                } & mask(width);
            }
            8 => {
                let k = op & 0x0FFF_FFFF;
                if keys_held & k != k {
                    i = skip_block(words, i + n, true);
                    continue;
                }
            }
            9 => {
                let (c, d, s1, imm) = (nib(op, 2), nib(op, 3) as usize, nib(op, 4) as usize, nib(op, 5));
                let a = st.regs[s1];
                let b = if imm == 1 {
                    if width == 8 { ((w(i + 1) as u64) << 32) | w(i + 2) as u64 } else { w(i + 1) as u64 }
                } else {
                    st.regs[nib(op, 6) as usize]
                };
                let r = match c {
                    0 => a.wrapping_add(b),
                    1 => a.wrapping_sub(b),
                    2 => a.wrapping_mul(b),
                    3 => a.wrapping_shl(b as u32),
                    4 => a.wrapping_shr(b as u32),
                    5 => a & b,
                    6 => a | b,
                    7 => !a,
                    8 => a ^ b,
                    _ => a,
                };
                st.regs[d] = r & mask(width);
            }
            0xA => {
                let (s, r, inc, o, x) = (nib(op, 2) as usize, nib(op, 3) as usize, nib(op, 4), nib(op, 5), nib(op, 6));
                let a40 = ((op as u64 & 0xF) << 32) | w(i + 1) as u64;
                let a = match o {
                    1 => st.regs[r].wrapping_add(st.regs[x as usize]),
                    2 => st.regs[r].wrapping_add(a40),
                    3 => mem_base(x).wrapping_add(st.regs[r]),
                    4 => mem_base(x).wrapping_add(a40),
                    5 => mem_base(x).wrapping_add(st.regs[r]).wrapping_add(a40),
                    _ => st.regs[r],
                };
                wr(mem, a, width, st.regs[s]);
                if inc != 0 {
                    st.regs[r] = st.regs[r].wrapping_add(width as u64);
                }
            }
            0xC => match nib(op, 1) {
                0 => {
                    let (width, c, s, x) = (nib(op, 2), nib(op, 3), nib(op, 4) as usize, nib(op, 5));
                    let a = st.regs[s] & mask(width);
                    let p6 = nib(op, 6);
                    let p7 = nib(op, 7);
                    let a40 = ((p7 as u64) << 32) | w(i + 1) as u64;
                    let b = match x {
                        0 => rd(mem, mem_base(p6).wrapping_add(a40), width),
                        1 => rd(mem, mem_base(p6).wrapping_add(st.regs[p7 as usize]), width),
                        2 => rd(mem, st.regs[p6 as usize].wrapping_add(a40), width),
                        3 => rd(mem, st.regs[p6 as usize].wrapping_add(st.regs[p7 as usize]), width),
                        4 => if width == 8 { ((w(i + 1) as u64) << 32) | w(i + 2) as u64 } else { w(i + 1) as u64 },
                        _ => st.regs[p6 as usize],
                    } & mask(width);
                    if !cmp(c, a, b) {
                        i = skip_block(words, i + n, true);
                        continue;
                    }
                }
                1 => {
                    let (d, s, x) = (nib(op, 3) as usize, nib(op, 5) as usize, nib(op, 6));
                    match x {
                        0 => st.regs[d] = st.saved[s],
                        1 => st.saved[d] = st.regs[s],
                        2 => st.saved[d] = 0,
                        3 => st.regs[d] = 0,
                        _ => {}
                    }
                }
                2 => {
                    let (x, m) = (nib(op, 2), op & 0xFFFF);
                    for k in 0..16 {
                        if m & (1 << k) != 0 {
                            match x {
                                0 => st.regs[k] = st.saved[k],
                                1 => st.saved[k] = st.regs[k],
                                2 => st.saved[k] = 0,
                                3 => st.regs[k] = 0,
                                _ => {}
                            }
                        }
                    }
                }
                3 => {
                    let idx = ((op >> 4) & 0xFF) as usize;
                    let r = (op & 0xF) as usize;
                    if idx < 0x80 {
                        st.regs[r] = st.statics[idx];
                    } else {
                        st.statics[idx & 0x7F] = st.regs[r];
                    }
                }
                _ => {}
            },
            _ => {}
        }
        i += n;
    }
}

/// Hold one unit's switched-on quick cheats. Runs every tick from the cheat
/// thread, so it keeps applying while the in-game menu is closed and to a
/// unit whose HP has just reached 0.
fn apply_unit(mem:&dyn Memory,a:u64,c:UnitCheats,level_due:bool,rejected:&mut u64){
 let mut record=[0u8;unit::LEN];
 if !mem.read(a,&mut record)||!looks_like_unit(&record){*rejected+=1;return;}
 if c.max_stats{for off in std::iter::once(unit::BASE_HP).chain(unit::STAT_OFFSETS){if !mem.write(a+off,&u16::from(unit::MAX_STAT).to_le_bytes()){*rejected+=1;}}}
 if c.infinite_hp{
  // No relationship between base HP and the displayed maximum has been assumed.
  if !(1..=999).contains(&c.hp_target)||!mem.write(a+unit::HP,&c.hp_target.to_le_bytes()){*rejected+=1;}
 }
 if c.quick_level&&level_due&&record[unit::LEVEL as usize]<unit::MAX_LEVEL{
  let level=record[unit::LEVEL as usize]+1;let exp=u32::from_le_bytes(record[44..48].try_into().unwrap());let new_exp=(u32::from(level)-1)*100+exp%100;
  if !mem.write(a+unit::EXP,&new_exp.to_le_bytes())||!mem.write(a+unit::LEVEL,&[level]){*rejected+=1;}
 }
}

// ------------------------------------------------------- party / free time

/// Find the live convoy by the shape of the current save's convoy. The save's
/// rows are fixed and mostly empty, so the first filled row supplies a strong
/// signature (its quantity is wild, because pickups change it).
pub fn find_item_multiplier(
    mem: &(dyn Memory + Sync),
    save_dir: &std::path::Path,
    factor: u32,
) -> Result<ItemMultiplier, String> {
    let (slot, convoy) = newest_convoy(save_dir)?;
    let pattern = convoy
        .pattern(&slot.payload)
        .ok_or("세이브의 수송대가 비어 있습니다. 아이템을 획득하거나 구입한 뒤 저장하고 다시 시도하세요.")?;
    let found = aob_scan_parallel(mem, GUEST_RANGE.0, GUEST_RANGE.1, &pattern)
        .or_else(|| aob_scan_parallel(mem, 0x1_0000, 0x7FFF_FFFF_FFFF, &pattern))
        .ok_or("수송대를 찾지 못했습니다. 선택한 세이브를 게임에서 불러온 뒤 다시 시도하세요.")?;
    // The pattern begins at the `Transporter` copy's pointer, so the match is
    // the convoy base; the count follows at +5.
    let base = found;
    let mut head = [0u8; 3];
    if !mem.read(base + 4, &mut head) || head[0] != 1 {
        return Err("수송대 데이터의 위치가 바뀌었습니다. 다시 검색하세요.".into());
    }
    let count = u16::from_le_bytes([head[1], head[2]]) as usize;
    if count != convoy.count {
        return Err("게임과 선택한 세이브의 아이템 슬롯 수가 다릅니다. 현재 슬롯에서 저장한 뒤 다시 시도하세요.".into());
    }
    let span = convoy.slots.iter().map(|row| row.qty_at + 7).max().unwrap_or(0);
    let mut slots = Vec::with_capacity(convoy.slots.len());
    let mut last_qty = Vec::with_capacity(convoy.slots.len());
    let mut last_item = Vec::with_capacity(convoy.slots.len());
    for row in &convoy.slots {
        let qty_at = row.qty_at as u64;
        let mut qb = [0u8; 2];
        if !mem.read(base + qty_at, &mut qb) {
            return Err("수송대 슬롯을 읽지 못했습니다.".into());
        }
        let qty = u16::from_le_bytes(qb);
        let item = if qty > 0 {
            let mut tag = [0u8; 1];
            if !mem.read(base + row.tag_at as u64, &mut tag) || !matches!(tag[0], 0x41 | 0x61) {
                return Err("지원하지 않는 아이템 데이터 형식입니다.".into());
            }
            let mut ib = [0u8; 4];
            if !mem.read(base + row.item_at as u64, &mut ib) {
                return Err("수송대의 아이템 ID를 읽지 못했습니다.".into());
            }
            u32::from_le_bytes(ib)
        } else {
            0
        };
        slots.push(LiveConvoySlot {
            qty_at,
            tag_at: row.tag_at as u64,
            item_at: row.item_at as u64,
        });
        last_qty.push(qty);
        last_item.push(item);
    }
    Ok(ItemMultiplier { base, span, factor: factor.max(2), slots, last_qty, last_item, single: single_item_ids() })
}

fn newest_convoy(save_dir: &std::path::Path) -> Result<(crate::savefile::Slot, crate::savefile::Convoy), String> {
    for (path, _) in crate::saves::slots(save_dir) {
        let Ok(slot) = crate::savefile::Slot::open(&path) else {
            continue;
        };
        if let Some(convoy) = slot.convoy() {
            return Ok((slot, convoy));
        }
    }
    Err("수송대가 있는 세이브를 찾지 못했습니다. 세이브 폴더와 슬롯을 확인하세요.".into())
}

/// Keep the free-time clock at the value the current save was taken at. The
/// clock advances in six-hour blocks, and each block is a free-time turn; not
/// letting the clock cross a boundary is the closest live equivalent of a
/// maximum action-point pool in this game.
pub fn find_clock_freeze(
    mem: &(dyn Memory + Sync),
    save_dir: &std::path::Path,
) -> Result<ClockFreeze, String> {
    for (path, _) in crate::saves::slots(save_dir) {
        let Ok(slot) = crate::savefile::Slot::open(&path) else {
            continue;
        };
        let Some(clock) = slot.game_clock() else {
            continue;
        };
        let addresses = scan_clock(mem, &clock);
        if addresses.is_empty() {
            return Err("저장된 시계를 찾지 못했습니다. 선택한 세이브를 불러오고 자유시간 화면에서 다시 켜세요.".into());
        }
        let exact = addresses.iter().all(|a| { let mut b = [0u8; 7]; mem.read(*a, &mut b) && b == clock });
        let value = if exact { clock.to_vec() } else { clock[..6].to_vec() };
        return Ok(ClockFreeze { addresses, value });
    }
    Err("자유시간 시계가 있는 세이브를 찾지 못했습니다. 자유시간 중 저장한 뒤 다시 시도하세요.".into())
}

fn scan_clock(mem: &(dyn Memory + Sync), clock: &[u8; 7]) -> Vec<u64> {
    let exact: Vec<Option<u8>> = clock.iter().copied().map(Some).collect();
    let mut found = aob_scan_all(mem, GUEST_RANGE.0, GUEST_RANGE.1, &exact, 64);
    if found.is_empty() {
        found = aob_scan_all(mem, 0x1_0000, 0x7FFF_FFFF_FFFF, &exact, 64);
    }
    if found.is_empty() {
        // Some builds keep the seconds byte elsewhere; hold the date and time
        // to the minute, which is all a six-hour turn boundary needs.
        let minute: Vec<Option<u8>> = clock[..6].iter().copied().map(Some).collect();
        found = aob_scan_all(mem, GUEST_RANGE.0, GUEST_RANGE.1, &minute, 64);
        if found.is_empty() {
            found = aob_scan_all(mem, 0x1_0000, 0x7FFF_FFFF_FFFF, &minute, 64);
        }
    }
    found
}

/// Compare every convoy row with the previous tick. A gain is multiplied only
/// when that row already held a stack of the same item, and never for gear that
/// ReWeaver's item table marks as one-per-slot. A use, sale or newly filled row
/// is only recorded. Returns the number of writes the game refused.
pub fn apply_item_multiplier(mem: &dyn Memory, m: &mut ItemMultiplier) -> u64 {
    let factor = m.factor.max(2) as u32;
    let mut buf = vec![0u8; m.span];
    if !mem.read(m.base, &mut buf) {
        return 1;
    }
    let mut rejected = 0u64;
    for i in 0..m.slots.len() {
        let row = m.slots[i];
        let at = row.qty_at as usize;
        let Some(qb) = buf.get(at..at + 2) else {
            rejected += 1;
            continue;
        };
        let qty = u16::from_le_bytes([qb[0], qb[1]]);
        let mut item = 0u32;
        if qty > 0 {
            let tag_at = row.tag_at as usize;
            let item_at = row.item_at as usize;
            match (buf.get(tag_at), buf.get(item_at..item_at + 4)) {
                (Some(&tag), Some(ib)) if matches!(tag, 0x41 | 0x61) => {
                    item = u32::from_le_bytes([ib[0], ib[1], ib[2], ib[3]]);
                }
                _ => rejected += 1,
            }
        }
        let last = m.last_qty[i];
        let last_item = m.last_item[i];
        // Gear takes a slot per copy and always has quantity 1. Requiring an
        // existing stack of the same item means a newly filled row is never
        // rewritten; the item list additionally protects gear even if a save
        // editor or an earlier build left a larger quantity in its row.
        let existing_stack = last_item == item && last >= 2;
        if qty > last && item != 0 && existing_stack && !m.single.contains(&item) {
            let wanted = (last as u32).saturating_add((qty as u32 - last as u32).saturating_mul(factor));
            let new = wanted.min(9999).max(qty as u32) as u16;
            if new != qty {
                if mem.write(m.base + row.qty_at, &new.to_le_bytes()) {
                    m.last_qty[i] = new;
                    buf[at..at + 2].copy_from_slice(&new.to_le_bytes());
                } else {
                    rejected += 1;
                    m.last_qty[i] = qty;
                }
            } else {
                m.last_qty[i] = qty;
            }
            m.last_item[i] = item;
        } else {
            m.last_qty[i] = qty;
            m.last_item[i] = item;
        }
    }
    rejected
}

pub fn apply_clock_freeze(mem: &dyn Memory, c: &ClockFreeze) -> u64 {
    c.addresses.iter().filter(|a| !mem.write(**a, &c.value)).count() as u64
}

// ------------------------------------------------------------------ runner

/// The quick cheats switched on for one unit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnitCheats {
    pub infinite_hp: bool,
    pub hp_target:u16,
    pub quick_level: bool,
    pub max_stats: bool,
}

/// What the cheat thread applies, shared with the launcher's UI.
#[derive(Default)]
pub struct Shared {
    /// Atmosphere codes switched on (master codes first).
    pub codes: Vec<Code>,
    /// Frozen values: address and the bytes kept there.
    pub freezes: Vec<(u64, Vec<u8>)>,
    /// Units with a quick cheat switched on: the record's address and the
    /// cheats to hold there, applied by the cheat thread every tick.
    pub units: Vec<(u64, UnitCheats)>,
    /// A live convoy watch: gains are multiplied as the game writes them.
    pub item_multiplier: Option<ItemMultiplier>,
    /// The free-time clock held still, so its six-hour turns do not advance.
    pub clock_freeze: Option<ClockFreeze>,
    /// Writes the game refused since the units were found.
    pub rejected: u64,
    /// The game's process id while attached.
    pub attached: Option<u32>,
    pub stop: bool,
}

pub type Handle = std::sync::Arc<std::sync::Mutex<Shared>>;

thread_local! {
    static OPEN: std::cell::RefCell<Option<std::sync::Arc<process::Process>>> = const { std::cell::RefCell::new(None) };
    static OPEN_NAME: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The game's process, opened for reading and writing, while it runs. Off Windows the process list does
/// not exist, so this is always None and every caller treats the game as not running.
pub fn game() -> Option<std::sync::Arc<process::Process>> {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let target = crate::config::Config::target_exe();
        OPEN_NAME.with(|name| { let mut n=name.borrow_mut(); if *n != target { *o=None; *n=target.clone(); } });
        if o.as_ref().is_some_and(|p| !p.alive()) {
            *o = None;
        }
        if o.is_none() {
            *o = process::find(&target).and_then(process::Process::open).map(std::sync::Arc::new);
        }
        o.clone()
    })
}

/// Start the thread that applies codes and freezes about 60 times a second
/// while the game runs.
pub fn start() -> Handle {
    let h: Handle = Default::default();
    let shared = h.clone();
    std::thread::Builder::new()
        .name("cheats".into())
        .spawn(move || {
            let mut vm = VmState::default();
            let mut idle = 0u32;
            let mut seen: Option<u32> = None;
            let mut leveled = std::time::Instant::now();
            loop {
                let proc = game();
                let pid = proc.as_ref().map(|p| p.pid);
                let (codes, freezes, units, party_active) = {
                    let mut s = shared.lock().unwrap();
                    if s.stop {
                        return;
                    }
                    if pid != seen {
                        vm = VmState::default();
                        // Another run of the game (or none): addresses and
                        // records from the old one mean nothing now.
                        s.units.clear();
                        s.freezes.clear();
                        s.item_multiplier = None;
                        s.clock_freeze = None;
                        s.rejected = 0;
                        seen = pid;
                    }
                    s.attached = pid;
                    let party = s.item_multiplier.is_some() || s.clock_freeze.is_some();
                    (s.codes.clone(), s.freezes.clone(), s.units.clone(), party)
                };
                if codes.is_empty() && freezes.is_empty() && units.is_empty() && !party_active {
                    // Only look for the game now and then when there is nothing to apply.
                    idle += 1;
                    if idle % 60 == 0 {
                        shared.lock().unwrap().attached = pid;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(16));
                    continue;
                }
                if let Some(p) = proc {
                    let k = held_keys();
                    for c in &codes {
                        run(&c.words, &mut vm, p.as_ref(), k);
                    }
                    for (a, b) in &freezes {
                        p.write(*a, b);
                    }
                    let due = leveled.elapsed() >= std::time::Duration::from_millis(250);
                    let mut rejected = 0u64;
                    for (a, c) in &units {
                        apply_unit(p.as_ref(), *a, *c, due, &mut rejected);
                    }
                    if due && units.iter().any(|(_, c)| c.quick_level) {
                        leveled = std::time::Instant::now();
                    }
                    let mut s = shared.lock().unwrap();
                    if let Some(m) = s.item_multiplier.as_mut() {
                        rejected += apply_item_multiplier(p.as_ref(), m);
                    }
                    if let Some(c) = &s.clock_freeze {
                        rejected += apply_clock_freeze(p.as_ref(), c);
                    }
                    if rejected > 0 {
                        s.rejected += rejected;
                    }
                } else {
                    vm = VmState::default();
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        })
        .expect("starting the cheat thread");
    h
}

/// Where cheats are kept: Atmosphere `.txt` files and Cheat Engine `.CT` tables.
pub fn dir() -> Option<std::path::PathBuf> {
    crate::engine::run_dir().map(|d| d.join("cheats"))
}

/// The names of the codes switched on, per file, kept in `cheats/enabled.json`.
pub fn load_enabled(dir: &std::path::Path) -> HashMap<String, Vec<String>> {
    std::fs::read_to_string(dir.join("enabled.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_enabled(dir: &std::path::Path, e: &HashMap<String, Vec<String>>) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("enabled.json"), serde_json::to_string_pretty(e).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A flat memory for tests: the heap's first 64 KiB.
    struct Fake(Mutex<Vec<u8>>);
    impl Memory for Fake {
        fn read(&self, a: u64, b: &mut [u8]) -> bool {
            let m = self.0.lock().unwrap();
            let Some(o) = a.checked_sub(HEAP_BASE).map(|o| o as usize) else { return false };
            if o + b.len() > m.len() {
                return false;
            }
            b.copy_from_slice(&m[o..o + b.len()]);
            true
        }
        fn write(&self, a: u64, d: &[u8]) -> bool {
            let mut m = self.0.lock().unwrap();
            let Some(o) = a.checked_sub(HEAP_BASE).map(|o| o as usize) else { return false };
            if o + d.len() > m.len() {
                return false;
            }
            m[o..o + d.len()].copy_from_slice(d);
            true
        }
        fn regions(&self, lo: u64, hi: u64) -> Vec<(u64, u64)> {
            let (s, e) = (HEAP_BASE, HEAP_BASE + self.0.lock().unwrap().len() as u64);
            if e <= lo || s >= hi { vec![] } else { vec![(s.max(lo), e.min(hi))] }
        }
    }

    fn fake() -> Fake {
        Fake(Mutex::new(vec![0; 0x10000]))
    }

    #[test]
    fn static_store_and_pointer_chain() {
        let m = fake();
        // [heap+0x100] = heap+0x2000 (a pointer); then write 999 at [ptr]+0x10.
        m.write(HEAP_BASE + 0x100, &(HEAP_BASE + 0x2000).to_le_bytes());
        let codes = parse_codes(
            "[Gold]\n04100000 00000040 0000270F\n[Chain]\n58100000 00000100\n78000000 00000010\n64000000 00000000 000003E7\n",
        )
        .unwrap();
        assert_eq!(codes.len(), 2);
        let mut st = VmState::default();
        for c in &codes {
            run(&c.words, &mut st, &m, 0);
        }
        assert_eq!(rd(&m, HEAP_BASE + 0x40, 4), 9999);
        assert_eq!(rd(&m, HEAP_BASE + 0x2010, 4), 999);
    }

    #[test]
    fn conditionals_and_keys() {
        let m = fake();
        m.write(HEAP_BASE + 0x10, &5u32.to_le_bytes());
        // if [heap+0x10] == 5 { [heap+0x20] = 1 } else { [heap+0x20] = 2 }
        let c = parse_codes("[c]\n14150000 00000010 00000005\n04100000 00000020 00000001\n21000000\n04100000 00000020 00000002\n20000000\n").unwrap();
        run(&c[0].words, &mut VmState::default(), &m, 0);
        assert_eq!(rd(&m, HEAP_BASE + 0x20, 4), 1);
        m.write(HEAP_BASE + 0x10, &6u32.to_le_bytes());
        run(&c[0].words, &mut VmState::default(), &m, 0);
        assert_eq!(rd(&m, HEAP_BASE + 0x20, 4), 2);
        // while A is held, [heap+0x30] = 7
        let k = parse_codes("[k]\n80000001\n04100000 00000030 00000007\n20000000\n").unwrap();
        run(&k[0].words, &mut VmState::default(), &m, 0);
        assert_eq!(rd(&m, HEAP_BASE + 0x30, 4), 0);
        run(&k[0].words, &mut VmState::default(), &m, keys::A);
        assert_eq!(rd(&m, HEAP_BASE + 0x30, 4), 7);
    }

    #[test]
    fn loops_write_runs() {
        let m = fake();
        // r1 = heap+0x400; loop 4 { [r1] = 0x63 (1 byte), r1 += 1 }
        let c = parse_codes("[l]\n40010000 00000078 00000400\n30000000 00000004\n61011000 00000000 00000063\n31000000\n").unwrap();
        run(&c[0].words, &mut VmState::default(), &m, 0);
        let mut b = [0u8; 5];
        m.read(HEAP_BASE + 0x400, &mut b);
        assert_eq!(b, [0x63, 0x63, 0x63, 0x63, 0]);
    }

    #[test]
    fn ce_tables_resolve_and_scan() {
        let xml = r#"<?xml version="1.0"?><CheatTable><CheatEntries>
          <CheatEntry><ID>37</ID><Description>"Dietrich Stats"</Description><VariableType>Auto Assembler Script</VariableType>
            <AssemblerScript>[ENABLE]
aobscanregion(diet, 20000000000, 30000000000, 32 32 14 5A 50 00 00 00)
registersymbol(diet)
[DISABLE]
unregistersymbol(diet)
</AssemblerScript>
            <CheatEntries><CheatEntry><ID>93</ID><Description>"Base"</Description><VariableType>4 Bytes</VariableType><Address>diet</Address>
              <CheatEntries><CheatEntry><ID>45</ID><Description>"XP"</Description><VariableType>4 Bytes</VariableType><Address>+26+6</Address></CheatEntry>
              <CheatEntry><ID>51</ID><Description>"Str"</Description><VariableType>Byte</VariableType><Address>+A</Address></CheatEntry></CheatEntries>
            </CheatEntry></CheatEntries></CheatEntry>
        </CheatEntries></CheatTable>"#;
        let t = parse_table("t", xml).unwrap();
        let e = &t.entries[0];
        assert_eq!(e.description, "Dietrich Stats");
        assert_eq!(e.scans.len(), 1);
        assert!(!e.unsupported_script);
        let base = &e.children[0];
        assert_eq!(base.children[0].var, Some(VarType::Bytes4));

        let m = fake();
        m.write(HEAP_BASE + 0x1234, &[0x32, 0x32, 0x14, 0x5A, 0x50, 0, 0, 0]);
        let at = aob_scan(&m, GUEST_RANGE.0, GUEST_RANGE.1, &e.scans[0].pattern).unwrap();
        assert_eq!(at, HEAP_BASE + 0x1234);
        let mut syms = HashMap::new();
        syms.insert("diet".to_string(), at);
        let b = resolve(&base.address, None, &syms).unwrap();
        assert_eq!(resolve("+26+6", Some(b), &syms), Some(at + 0x2C));
        assert_eq!(resolve("DIET +44", None, &syms), Some(at + 0x44));
        assert_eq!(resolve("+A", None, &syms), None);
        assert_eq!(VarType::Bytes2.format(&[0xFF, 0xFF], true), "-1");
        assert_eq!(VarType::Byte.encode("200"), Some(vec![200]));
    }

    /// A record as the community tables read it (Cai's in the supplied table):
    /// growth 23 14 05 05 14, max HP and stats as bytes, HP u16, level, XP u32.
    fn cai_record() -> Vec<u8> {
        let mut r = vec![0u8; unit::LEN];
        r[..5].copy_from_slice(&[35, 20, 5, 5, 20]);
        r[unit::BASE_HP as usize] = 200;
        for off in unit::STAT_OFFSETS {
            r[off as usize] = 200;
        }
        r[unit::HP as usize..unit::HP as usize + 2].copy_from_slice(&99u16.to_le_bytes());
        r[unit::LEVEL as usize] = 17;
        r[0x2C..0x30].copy_from_slice(&1626u32.to_le_bytes());
        r
    }

    #[test]
    fn finds_unit_records() {
        let m = fake();
        // The tables' record for Cai sits at 0x14633BEB1CC: 4-byte aligned,
        // not 8, which the old every-8 scan missed.
        m.write(HEAP_BASE + 0x804, &cai_record());
        let (units, _) = scan_units(&m, ScanUnitsConfig::default(), None, None);
        assert_eq!(units, vec![HEAP_BASE + 0x804]);
    }

    #[test]
    fn unit_cheats_hold_and_revive() {
        let m = fake();
        let at = HEAP_BASE + 0x900;
        let mut dead = cai_record();
        dead[unit::HP as usize..unit::HP as usize + 2].copy_from_slice(&0u16.to_le_bytes());
        m.write(at, &dead);
        assert!(looks_like_unit(&dead), "a unit at 0 HP is still a unit");
        let (units, _) = scan_units(&m, ScanUnitsConfig::default(), None, None);
        assert_eq!(units, vec![at]);

        let mut rejected = 0;
        let c = UnitCheats { infinite_hp: true, hp_target:200, quick_level: true, max_stats: true };
        apply_unit(&m, at, c, true, &mut rejected);
        assert_eq!(rd(&m, at + unit::BASE_HP, 1), 200);
        assert_eq!(rd(&m, at + unit::HP, 2), 200);
        assert_eq!(rd(&m, at + unit::LEVEL, 1), 18);
        assert_eq!(rejected, 0, "the fake accepts every write");

        // Maxed out, the level stops at the cap rather than running away.
        m.write(at + unit::LEVEL, &[unit::MAX_LEVEL]);
        apply_unit(&m, at, c, true, &mut rejected);
        assert_eq!(rd(&m, at + unit::LEVEL, 1), u64::from(unit::MAX_LEVEL));
    }

    #[test]
    fn item_gains_are_multiplied_once() {
        let m = fake();
        let base = HEAP_BASE + 0x2000;
        let item = 0x1122_3344u32;
        m.write(base + 0x10, &3u16.to_le_bytes());
        m.write(base + 0x12, &[0x41]);
        m.write(base + 0x13, &item.to_le_bytes());
        let mut watch = ItemMultiplier {
            base,
            span: 0x20,
            factor: 3,
            slots: vec![LiveConvoySlot { qty_at: 0x10, tag_at: 0x12, item_at: 0x13 }],
            last_qty: vec![3],
            last_item: vec![item],
            single: HashSet::new(),
        };
        // Picking up two more turns 3 into 3 + 2*3 = 9, not into 15.
        m.write(base + 0x10, &5u16.to_le_bytes());
        assert_eq!(apply_item_multiplier(&m, &mut watch), 0);
        assert_eq!(rd(&m, base + 0x10, 2), 9);
        // Spending some is recorded, not multiplied.
        m.write(base + 0x10, &2u16.to_le_bytes());
        apply_item_multiplier(&m, &mut watch);
        assert_eq!(rd(&m, base + 0x10, 2), 2);
        // One more becomes 2 + 1*3 = 5.
        m.write(base + 0x10, &3u16.to_le_bytes());
        apply_item_multiplier(&m, &mut watch);
        assert_eq!(rd(&m, base + 0x10, 2), 5);
        // A newly filled row is recorded, not multiplied: it may be one-slot
        // gear. Once the same item has a stack, later gains are multiplied.
        m.write(base + 0x10, &0u16.to_le_bytes());
        apply_item_multiplier(&m, &mut watch);
        m.write(base + 0x10, &1u16.to_le_bytes());
        apply_item_multiplier(&m, &mut watch);
        assert_eq!(rd(&m, base + 0x10, 2), 1);
    }

    #[test]
    fn a_one_slot_gear_item_is_left_alone() {
        let m = fake();
        let base = HEAP_BASE + 0x2400;
        let gear = 0x2f0d_2589u32; // Wooden Sword, from the bundled stack list.
        assert!(single_item_ids().contains(&gear), "the bundled list must mark the Wooden Sword as one-per-slot");
        let mut watch = ItemMultiplier {
            base,
            span: 0x20,
            factor: 3,
            slots: vec![LiveConvoySlot { qty_at: 0x10, tag_at: 0x12, item_at: 0x13 }],
            last_qty: vec![0],
            last_item: vec![0],
            single: single_item_ids(),
        };
        // The game fills an empty low-part slot with one copy.
        m.write(base + 0x10, &1u16.to_le_bytes());
        m.write(base + 0x12, &[0x41]);
        m.write(base + 0x13, &gear.to_le_bytes());
        assert_eq!(apply_item_multiplier(&m, &mut watch), 0);
        assert_eq!(rd(&m, base + 0x10, 2), 1, "a one-slot gear pickup stays one copy");
        // Even a row already showing a larger quantity is protected by the
        // one-per-slot list; this is the case an existing-stack check alone
        // would otherwise multiply.
        m.write(base + 0x10, &5u16.to_le_bytes());
        apply_item_multiplier(&m, &mut watch);
        m.write(base + 0x10, &6u16.to_le_bytes());
        assert_eq!(apply_item_multiplier(&m, &mut watch), 0);
        assert_eq!(rd(&m, base + 0x10, 2), 6, "gear quantity is never rewritten");
    }

    #[test]
    fn aob_scan_finds_every_copy() {
        let m = fake();
        let bytes = parse_aob("DE AD ?? EF").unwrap();
        for at in [0x300u64, 0x900, 0x1200] {
            m.write(HEAP_BASE + at, &[0xDE, 0xAD, 0x55, 0xEF]);
        }
        assert_eq!(
            aob_scan_all(&m, HEAP_BASE, HEAP_BASE + 0x10000, &bytes, 8),
            vec![HEAP_BASE + 0x300, HEAP_BASE + 0x900, HEAP_BASE + 0x1200]
        );
    }

    #[test]
    fn aob_patterns() {
        assert_eq!(parse_aob("19 00 ?? 4E"), Some(vec![Some(0x19), Some(0), None, Some(0x4E)]));
        assert_eq!(parse_aob("19004E"), Some(vec![Some(0x19), Some(0), Some(0x4E)]));
        assert_eq!(parse_aob("zz"), None);
    }

    /// Attaches to a running game: its memory is where the cheats expect it.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn live_game_memory() {
        let pid = process::find(GAME_EXE).expect("start the game first");
        let p = process::Process::open(pid).expect("open the game");
        let regions = p.regions(GUEST_RANGE.0, GUEST_RANGE.1);
        let total: u64 = regions.iter().map(|(a, b)| b - a).sum();
        println!("{} regions, {} MiB in the guest range", regions.len(), total >> 20);
        let heap: u64 = regions.iter().filter(|(a, _)| *a >= HEAP_BASE && *a < HEAP_BASE + (1 << 36)).map(|(a, b)| b - a).sum();
        let main: u64 = regions.iter().filter(|(a, _)| *a >= MAIN_BASE && *a < HEAP_BASE).map(|(a, b)| b - a).sum();
        println!("heap {} MiB, main module data {} KiB", heap >> 20, main >> 10);
        assert!(heap > 0);
        let (a, _) = regions.iter().find(|(a, _)| *a >= HEAP_BASE).copied().unwrap();
        let mut b = [0u8; 16];
        assert!(p.read(a, &mut b));
        assert!(p.write(a, &b), "write back the same bytes");
        let t = std::time::Instant::now();
        let none = aob_scan_parallel(&p, GUEST_RANGE.0, GUEST_RANGE.1, &parse_aob("DE AD BE EF 13 37 C0 DE 55 AA").unwrap());
        println!("parallel scan {:?} in {:?}", none, t.elapsed());
        p.write(a, &[0xDE, 0xAD, 0xBE, 0xEF, 0x13, 0x37, 0xC0, 0xDE, 0x55, 0xAA]);
        let found = aob_scan_parallel(&p, GUEST_RANGE.0, GUEST_RANGE.1, &parse_aob("DE AD BE EF 13 37 C0 DE 55 AA").unwrap());
        p.write(a, &b);
        assert_eq!(found, Some(a));
    }

    /// Lists the unit records found in a running game.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn live_units() {
        let pid = process::find(GAME_EXE).expect("start the game first");
        let p = process::Process::open(pid).unwrap();
        let t = std::time::Instant::now();
        let (units, prog) = scan_units(&p, ScanUnitsConfig::default(), None, None);
        println!("{} unit records in {:?} (progress: {}/{})", units.len(), t.elapsed(), prog.completed_pieces, prog.total_pieces);
        for a in units.iter().take(40) {
            let mut b = [0u8; unit::LEN];
            p.read(*a, &mut b);
            let u16s: Vec<u16> = (0..9).map(|i| u16::from_le_bytes([b[8 + 2 * i], b[9 + 2 * i]])).collect();
            println!("{a:#x} growth {:?} stats {:?} hp {} lv {} exp {}", &b[..5], u16s, u16::from_le_bytes([b[0x20], b[0x21]]), b[0x26], b[0x2C]);
        }
    }
}

#[cfg(test)]mod scanner_regressions{
 use super::*;use std::sync::atomic::{AtomicUsize,Ordering};
 struct Sparse{maps:Vec<(u64,u64)>,base:u64,data:Vec<u8>,fail_large:bool,alias_reads:AtomicUsize}
 impl Memory for Sparse{
  fn read(&self,a:u64,b:&mut[u8])->bool{if a<HEAP_BASE{self.alias_reads.fetch_add(1,Ordering::Relaxed);}if self.fail_large&&b.len()>8192{return false;}
   let Some(o)=a.checked_sub(self.base).map(|n|n as usize)else{return false;};let Some(end)=o.checked_add(b.len())else{return false;};let Some(data)=self.data.get(o..end)else{return false;};b.copy_from_slice(data);true}
  fn write(&self,_a:u64,_b:&[u8])->bool{panic!("scanner must never write")}
  fn regions(&self,lo:u64,hi:u64)->Vec<(u64,u64)>{self.maps.iter().filter_map(|&(s,e)|{let a=s.max(lo);let b=e.min(hi);(a<b).then_some((a,b))}).collect()}
 }
 fn fixture(offset:usize)->Sparse{let mut data=vec![0;65536];let mut record=[0;48];record[..5].copy_from_slice(&[35,20,5,5,20]);record[8]=80;record[32]=30;record[38]=17;record[44..48].copy_from_slice(&1626u32.to_le_bytes());data[offset..offset+48].copy_from_slice(&record);Sparse{maps:vec![(HEAP_BASE,HEAP_BASE+65536)],base:HEAP_BASE,data,fail_large:false,alias_reads:AtomicUsize::new(0)}}
 #[test]fn heap_precedes_large_alias_and_packed_records_are_found(){let mut m=fixture(0x803);m.maps.insert(0,(ALIAS_BASE,ALIAS_BASE+3*1024*1024*1024));let(units,p)=scan_units(&m,Default::default(),None,None);assert_eq!(units,vec![HEAP_BASE+0x803]);assert_eq!(m.alias_reads.load(Ordering::Relaxed),0);assert_eq!(p.scanned_bytes,65536);assert!(!p.budget_limited);}
 #[test]fn guest_heap_plan_is_not_capped_at_two_gib(){let mut m=fixture(0);m.maps=vec![(HEAP_BASE,HEAP_BASE+3*1024*1024*1024)];let(jobs,bytes,limited)=scan_plan(&m,&[(HEAP_BASE,HEAP_BASE+0x300000000)],None);assert_eq!(bytes,3*1024*1024*1024);assert_eq!(jobs.last().unwrap().owner_end,HEAP_BASE+bytes);assert!(!limited);let(_,bytes,limited)=scan_plan(&m,&[(HEAP_BASE,HEAP_BASE+0x300000000)],Some(2*1024*1024*1024));assert_eq!(bytes,2*1024*1024*1024);assert!(limited);}
 #[test]fn failed_large_read_retries_pages_and_keeps_cross_page_record(){let mut m=fixture(4096-20);m.fail_large=true;let(units,p)=scan_units(&m,Default::default(),None,None);assert_eq!(units,vec![HEAP_BASE+4096-20]);assert!(p.failed_reads>0);assert_eq!(p.unreadable_bytes,0);assert_eq!(p.scanned_bytes,65536);}
 #[test]fn diagnostics_count_signature_rejections_without_accepting_them(){let mut m=fixture(0x803);m.data[0x803+38]=0;let(units,p)=scan_units(&m,Default::default(),None,None);assert!(units.is_empty());assert!(p.signature_candidates>=1&&p.rejected_level>=1);}
 #[test]fn unreadable_pages_are_reported_instead_of_silent_success(){let mut m=fixture(0);m.data.clear();let(units,p)=scan_units(&m,Default::default(),None,None);assert!(units.is_empty());assert_eq!(p.scanned_bytes,0);assert_eq!(p.unreadable_bytes,65536);assert!(p.failed_reads>0);}
}

#[cfg(test)]mod extended_diagnostics_tests{
 use super::*;
 struct HostPlan;
 impl Memory for HostPlan{fn read(&self,_a:u64,_b:&mut[u8])->bool{panic!("planning must not read")}
 fn write(&self,_a:u64,_b:&[u8])->bool{panic!("diagnostic must not write")}
 fn regions(&self,lo:u64,hi:u64)->Vec<(u64,u64)>{let s=0x100000000u64.max(lo);let e=(0x100000000u64+3*1024*1024*1024).min(hi);if s<e{vec![(s,e)]}else{vec![]}}}
 #[test]fn host_default_plan_includes_data_after_two_gib(){let c=ScanUnitsConfig::default();assert_eq!(c.max_fallback_bytes,u64::MAX);let(jobs,bytes,limited)=scan_plan(&HostPlan,&[(0x10000,GUEST_RANGE.0)],None);assert_eq!(bytes,3*1024*1024*1024);assert!(!limited);assert!(jobs.last().unwrap().start>=0x100000000u64+2*1024*1024*1024);}
 #[test]fn numeric_diagnostics_prioritize_hp_passes_but_do_not_validate_them(){let mut samples=Vec::new();for i in 0..30{keep_sample(&mut samples,LayoutSample{address:i,rank:3,..Default::default()});}keep_sample(&mut samples,LayoutSample{address:999,rank:2,..Default::default()});assert_eq!(samples.len(),16);assert_eq!(samples[0].address,999);assert_eq!(samples[0].rank,2);}
}

#[cfg(test)]mod reference_diagnostic_tests{
 use super::*;
 #[test]fn supplied_values_rank_samples_without_accepting_bad_records(){
  let mut data=[0u8;128];data[..5].copy_from_slice(&[35,20,5,5,20]);data[8]=80;data[32..34].copy_from_slice(&1000u16.to_le_bytes());data[38]=31;data[64..66].copy_from_slice(&55u16.to_le_bytes());
  let mut batch=Batch::default();inspect_chunk(&data,HEAP_BASE,1,None,std::time::Instant::now()+std::time::Duration::from_secs(1),ScanUnitsConfig{reference_hp:55,reference_level:31,..Default::default()},&mut batch);
  assert!(batch.units.is_empty());assert_eq!(batch.bad_hp,1);assert_eq!(batch.samples[0].reference_score,6);
 }
}

#[cfg(test)]mod observed_layout_regressions{
 use super::*;use std::sync::Mutex;
 const OBSERVED:[u8;48]=[20,90,20,90,50,0,0,0,25,0,18,0,9,0,13,0,7,0,8,0,12,0,15,0,14,0,0,0,0,0,1,0,55,0,0,0,0,0,31,0,0,0,0,0,238,11,0,0];
 struct Game(Mutex<Vec<u8>>);
 impl Memory for Game{
  fn read(&self,a:u64,b:&mut[u8])->bool{let Some(o)=a.checked_sub(HEAP_BASE).map(|n|n as usize)else{return false;};let bytes=self.0.lock().unwrap();let Some(data)=bytes.get(o..o+b.len())else{return false;};b.copy_from_slice(data);true}
  fn write(&self,a:u64,b:&[u8])->bool{let Some(o)=a.checked_sub(HEAP_BASE).map(|n|n as usize)else{return false;};let mut bytes=self.0.lock().unwrap();let Some(out)=bytes.get_mut(o..o+b.len())else{return false;};out.copy_from_slice(b);true}
  fn regions(&self,lo:u64,hi:u64)->Vec<(u64,u64)>{let s=HEAP_BASE.max(lo);let e=(HEAP_BASE+self.0.lock().unwrap().len()as u64).min(hi);if s<e{vec![(s,e)]}else{vec![]}}
 }
 fn game()->Game{let mut b=vec![0;65536];b[0x100..0x130].copy_from_slice(&OBSERVED);Game(Mutex::new(b))}
 #[test]fn real_log_record_hp55_level31_is_a_candidate_with_base_hp25(){assert!(looks_like_unit(&OBSERVED));let m=game();let(found,p)=scan_units(&m,Default::default(),None,None);assert_eq!(found,vec![HEAP_BASE+0x100]);assert_eq!(p.rejected_hp,0);}
 #[test]fn hp_hold_uses_explicit_target_and_preserves_base_hp(){let m=game();let mut rejected=0;apply_unit(&m,HEAP_BASE+0x100,UnitCheats{infinite_hp:true,hp_target:55,..Default::default()},false,&mut rejected);let b=m.0.lock().unwrap();assert_eq!(u16::from_le_bytes([b[0x120],b[0x121]]),55);assert_eq!(u16::from_le_bytes([b[0x108],b[0x109]]),25);assert_eq!(rejected,0);}
 #[test]fn quick_level_keeps_cumulative_experience_consistent(){let m=game();let mut rejected=0;apply_unit(&m,HEAP_BASE+0x100,UnitCheats{quick_level:true,..Default::default()},true,&mut rejected);let b=m.0.lock().unwrap();assert_eq!(b[0x126],32);assert_eq!(u32::from_le_bytes(b[0x12c..0x130].try_into().unwrap()),3154);assert_eq!(rejected,0);}
 #[test]fn stale_or_invalid_base_stats_are_not_written(){let m=game();m.0.lock().unwrap()[0x109]=99;let before=m.0.lock().unwrap().clone();let mut rejected=0;apply_unit(&m,HEAP_BASE+0x100,UnitCheats{infinite_hp:true,hp_target:55,max_stats:true,..Default::default()},true,&mut rejected);assert_eq!(*m.0.lock().unwrap(),before);assert_eq!(rejected,1);}
}

pub fn prioritize_units(mem:&dyn Memory,units:&mut[u64],reference_hp:u16,reference_level:u8){
 units.sort_by_cached_key(|&a|{let mut b=[0u8;48];let score=if mem.read(a,&mut b)&&looks_like_unit(&b){u8::from(reference_level>0&&b[38]==reference_level)*2+u8::from(reference_hp>0&&u16::from_le_bytes([b[32],b[33]])==reference_hp)}else{0};(std::cmp::Reverse(score),a)});
}
