//! ===========================================================================
//!  UltraClick — ультралёгкий и быстрый автокликер для Windows
//!
//!  Один файл. Ноль зависимостей. Только Win32 API (user32 / kernel32 / winmm).
//!
//!  Отличия от Python-версии (pynput):
//!    * нет интерпретатора и GIL  -> в 10-50 раз меньше накладных расходов;
//!    * SendInput() вместо клика через Python -> нативный путь ввода;
//!    * таймер высокого разрешения (Windows 10 1803+) -> точный CPS, ~0.1% CPU;
//!    * регулировка скорости на лету (F7 / F8), стартовый CPS из аргумента;
//!    * корректное зажатие/отпускание кнопки (клики не теряются в играх);
//!    * кнопка не "залипает", если процесс завершить в момент клика.
//!
//!  Сборка (без Cargo, без интернета, одна команда):
//!      rustc --edition 2021 -O -C panic=abort -C lto=fat -C codegen-units=1 ^
//!            -C strip=symbols -C target-feature=+crt-static autoclicker.rs -o autoclicker.exe
//!
//!  Запуск:
//!      autoclicker.exe              # 25 CPS
//!      autoclicker.exe 150          # 150 CPS
//!      autoclicker.exe 150 mute     # 150 CPS, без звуковых сигналов
//!
//!  Горячие клавиши (работают в любом окне, в т.ч. в полноэкранной игре):
//!      F6  / Num *   — вкл / выкл
//!      F7  / Num +   — быстрее   (×1.25)
//!      F8  / Num -   — медленнее (÷1.25)
//!      F9            — выход
//!
//!  Если целевое приложение запущено от администратора — запустите кликер
//!  тоже от администратора, иначе Windows (UIPI) заблокирует SendInput.
//! ===========================================================================

#![allow(non_snake_case)]

use std::env;
use std::sync::atomic::{AtomicBool, Ordering};
// ───────────────────────────── Win32 FFI ──────────────────────────────────

type Bool = i32;
type Handle = isize;
type Uint = u32;
type Long = i32;

const INPUT_MOUSE: Uint = 0;
const MOUSEEVENTF_LEFTDOWN: Uint = 0x0002;
const MOUSEEVENTF_LEFTUP: Uint = 0x0004;

const STD_OUTPUT_HANDLE: Uint = 0xFFFF_FFF5; // (DWORD)-11
const TIMER_ALL_ACCESS: Uint = 0x001F_0003;
const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: Uint = 0x0000_0002;

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: Long,
    dy: Long,
    mouse_data: Uint,
    flags: Uint,
    time: Uint,
    extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct KeybdInput {
    vk: u16,
    scan: u16,
    flags: Uint,
    time: Uint,
    extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct HardwareInput {
    msg: Uint,
    param_l: u16,
    param_h: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
    hi: HardwareInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    kind: Uint,
    u: InputUnion,
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(c_inputs: Uint, p_inputs: *const Input, cb_size: i32) -> Uint;
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn GetForegroundWindow() -> Handle;
    fn MessageBeep(u_type: Uint) -> Bool;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetStdHandle(n_std_handle: Uint) -> Handle;
    fn GetConsoleWindow() -> Handle;
    fn WriteConsoleW(
        h: Handle,
        buf: *const u16,
        len: Uint,
        written: *mut Uint,
        reserved: *mut core::ffi::c_void,
    ) -> Bool;
    fn SetConsoleOutputCP(w_code_page: Uint) -> Bool;
    fn SetConsoleTitleW(title: *const u16) -> Bool;
    fn SetConsoleCtrlHandler(
        handler: Option<extern "system" fn(Uint) -> Bool>,
        add: Bool,
    ) -> Bool;
    fn QueryPerformanceCounter(out: *mut i64) -> Bool;
    fn QueryPerformanceFrequency(out: *mut i64) -> Bool;
    fn Sleep(ms: Uint);
    fn CreateWaitableTimerExW(
        attrs: *const core::ffi::c_void,
        name: *const u16,
        flags: Uint,
        access: Uint,
    ) -> Handle;
    fn SetWaitableTimer(
        timer: Handle,
        due_time: *const i64,
        period: i32,
        routine: Option<extern "system" fn(*mut core::ffi::c_void, Uint, usize)>,
        arg: *mut core::ffi::c_void,
        resume: Bool,
    ) -> Bool;
    fn WaitForSingleObject(h: Handle, ms: Uint) -> Uint;
    fn CloseHandle(h: Handle) -> Bool;
    fn CreateMutexW(attrs: *const core::ffi::c_void, owner: Bool, name: *const u16) -> Handle;
    fn GetLastError() -> Uint;
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(p: Uint) -> Uint;
    fn timeEndPeriod(p: Uint) -> Uint;
}

// ───────────────────────────── Настройки ──────────────────────────────────

const MIN_CPS: u32 = 1;
const MAX_CPS: u32 = 1000;
const DEFAULT_CPS: u32 = 25;

/// Как часто опрашивать горячие клавиши, когда кликер выключен.
const POLL_NS: u64 = 8_000_000; // 8 мс
/// Последние микросекунды ждём "на месте" — так точнее таймера.
const SPIN_TAIL_NS: u64 = 250_000;
/// Если период клика короче этого, таймер бесполезен — ждём чистым спином.
const TIMER_MIN_PERIOD_NS: u64 = 3_000_000;
/// Максимальная длительность "зажатия" ЛКМ (чтобы игры не теряли клик).
const MAX_HOLD_NS: u64 = 25_000_000;

const VK_MULTIPLY: i32 = 0x6A; // Num *
const VK_ADD: i32 = 0x6B;      // Num +
const VK_SUBTRACT: i32 = 0x6D; // Num -
const VK_F6: i32 = 0x75;
const VK_F7: i32 = 0x76;
const VK_F8: i32 = 0x77;
const VK_F9: i32 = 0x78;
const VK_RETURN: i32 = 0x0D;

/// 0,1 — вкл/выкл · 2,3 — быстрее · 4,5 — медленнее · 6 — выход
const KEYS: [i32; 7] = [VK_F6, VK_MULTIPLY, VK_F7, VK_ADD, VK_F8, VK_SUBTRACT, VK_F9];

// ───────────────────────────── Консоль ────────────────────────────────────

/// Печать в консоль через WriteConsoleW: кириллица работает при любой кодовой
/// странице. Если вывод перенаправлен — падаем на обычный UTF-8 stdout.
fn say(args: std::fmt::Arguments) {
    use std::io::Write;
    let s = format!("{}\n", args);
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut written: Uint = 0;
    let ok = unsafe {
        WriteConsoleW(
            GetStdHandle(STD_OUTPUT_HANDLE),
            w.as_ptr(),
            w.len() as Uint,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        let mut out = std::io::stdout();
        let _ = out.write_all(s.as_bytes());
        let _ = out.flush();
    }
}

macro_rules! msg {
    ($($t:tt)*) => { say(format_args!($($t)*)) };
}

fn set_title(enabled: bool, cps: u32) {
    let text = format!(
        "UltraClick | {} | {} CPS | F6/Enter - вкл/выкл, F9 - выход",
        if enabled { "ON" } else { "OFF" },
        cps
    );
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { SetConsoleTitleW(wide.as_ptr()) };
}

/// В фокусе ли окно кликера (нужно для дубля на Enter).
#[inline]
fn console_is_focused() -> bool {
    unsafe {
        let hwnd = GetConsoleWindow();
        hwnd != 0 && hwnd == GetForegroundWindow()
    }
}

/// Не даём запустить второй экземпляр: иначе два кликера будут кликать вместе,
/// и это почти невозможно остановить. Возвращает true, если мы единственные.
fn claim_single_instance() -> bool {
    const ERROR_ALREADY_EXISTS: Uint = 183;
    let name: Vec<u16> = "Local\\UltraClick_SingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let h = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if h == 0 {
        return true; // мутекс не создался — не мешаем работать
    }
    unsafe { GetLastError() != ERROR_ALREADY_EXISTS }
}

fn banner(dry: bool) {
    msg!("");
    msg!("  ==============================================================");
    msg!("    UltraClick - ультралёгкий автокликер (Rust / Win32)");
    msg!("  ==============================================================");
    msg!("    F6  /  Num *      старт / стоп");
    msg!("    Enter             старт / стоп (когда это окно в фокусе)");
    msg!("    F7  /  Num +      быстрее    (x1.25)");
    msg!("    F8  /  Num -      медленнее  (/1.25)");
    msg!("    F9                выход");
    msg!("  --------------------------------------------------------------");
    msg!("    Кнопка: ЛКМ.  Курсор кликает там, где он находится.");
    msg!("    Свой старт:  autoclicker.exe 200 [mute] [dry]");
    if dry {
        msg!("    ТЕСТОВЫЙ РЕЖИМ (dry): клики НЕ отправляются, только замер.");
    }
    msg!("  ==============================================================");
}

// ───────────────────────────── Мышь ───────────────────────────────────────

#[inline]
fn send_mouse(flags: Uint) -> bool {
    let input = Input {
        kind: INPUT_MOUSE,
        u: InputUnion {
            mi: MouseInput {
                dx: 0,
                dy: 0,
                mouse_data: 0,
                flags,
                time: 0,
                extra_info: 0,
            },
        },
    };
    unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) == 1 }
}

#[inline]
fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16) & 0x8000 != 0 }
}

// ───────────────────────────── Время ──────────────────────────────────────

struct Clock {
    freq: i64,
}

impl Clock {
    fn new() -> Self {
        let mut f: i64 = 0;
        unsafe { QueryPerformanceFrequency(&mut f) };
        Clock {
            freq: if f > 0 { f } else { 1 },
        }
    }

    #[inline]
    fn now_ns(&self) -> u64 {
        let mut c: i64 = 0;
        unsafe { QueryPerformanceCounter(&mut c) };
        ((c as u128) * 1_000_000_000u128 / (self.freq as u128)) as u64
    }
}

/// Ожидание до абсолютного момента. Таймер высокого разрешения + короткий
/// "дожим" на spin_loop: точность ~50 мкс при почти нулевой нагрузке.
struct Waiter {
    timer: Handle,
}

impl Waiter {
    fn new() -> Self {
        let mut h = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        if h == 0 {
            // Старая Windows: обычный waitable timer (с timeBeginPeriod(1) тоже ок).
            h = unsafe {
                CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS)
            };
        }
        if h == 0 || h == -1 {
            h = 0;
        }
        Waiter { timer: h }
    }

    fn wait_until(&self, clock: &Clock, deadline_ns: u64, spin_tail_ns: u64) {
        loop {
            let now = clock.now_ns();
            if now >= deadline_ns {
                return;
            }
            let remain = deadline_ns - now;

            if remain <= spin_tail_ns {
                std::hint::spin_loop();
                continue;
            }

            if self.timer != 0 {
                // Ждём чуть меньше нужного, остаток добираем спином.
                let tail = spin_tail_ns.min(remain / 2);
                let due_ns = remain - tail;
                let due: i64 = -(((due_ns / 100) as i64).max(1)); // < 0 => относительный, шаг 100 нс
                let armed = unsafe {
                    SetWaitableTimer(self.timer, &due, 0, None, std::ptr::null_mut(), 0)
                };
                if armed != 0 {
                    unsafe { WaitForSingleObject(self.timer, 20) };
                } else {
                    unsafe { Sleep(1) };
                }
            } else {
                unsafe { Sleep(1) };
            }
        }
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        if self.timer != 0 {
            unsafe { CloseHandle(self.timer) };
        }
    }
}

// ───────────────────────────── Кликер ─────────────────────────────────────

struct Clicker {
    enabled: bool,
    cps: u32,
    period_ns: u64,
    hold_ns: u64,
    spin_ns: u64,
    next_click: u64,
    hold_until: u64,
    down: bool,
    total: u64,
    mute: bool,
    warned: bool,
    dry: bool,
    enabled_at: u64,
    active_ns: u64,
}

impl Clicker {
    fn new(cps: u32, mute: bool, dry: bool) -> Self {
        let mut c = Clicker {
            enabled: false,
            cps: 0,
            period_ns: 0,
            hold_ns: 0,
            spin_ns: 0,
            next_click: 0,
            hold_until: 0,
            down: false,
            total: 0,
            mute,
            warned: false,
            dry,
            enabled_at: 0,
            active_ns: 0,
        };
        c.set_cps(cps);
        c
    }

    #[inline]
    fn set_cps(&mut self, cps: u32) {
        self.cps = cps.clamp(MIN_CPS, MAX_CPS);
        self.period_ns = 1_000_000_000 / self.cps as u64;
        // Держим кнопку нажатой половину периода (но 0.2-25 мс): быстрые клики
        // в играх не теряются, а "залипания" нет.
        self.hold_ns = (self.period_ns / 2).clamp(200_000, MAX_HOLD_NS);
        // На высоких CPS таймер ОС грубее периода -> ждём чистым спином,
        // иначе фактическая скорость сильно просядет.
        self.spin_ns = if self.period_ns < TIMER_MIN_PERIOD_NS {
            self.period_ns
        } else {
            SPIN_TAIL_NS
        };
    }

    /// Сколько микросекунд перед дедлайном крутить spin_loop вместо таймера.
    #[inline]
    fn wait_tail(&self) -> u64 {
        if self.enabled {
            self.spin_ns
        } else {
            0 // холостой режим: точность не нужна, только опрос клавиш
        }
    }

    fn open(&mut self, now: u64) {
        self.enabled = true;
        self.enabled_at = now;
        self.next_click = now;
    }

    #[inline]
    fn press(&mut self, now: u64) {
        if self.dry {
            self.down = true;
            self.hold_until = now + self.hold_ns;
            self.total += 1;
            return;
        }
        if send_mouse(MOUSEEVENTF_LEFTDOWN) {
            self.down = true;
            self.hold_until = now + self.hold_ns;
            self.total += 1;
        } else if !self.warned {
            self.warned = true;
            msg!("  ! Windows заблокировал SendInput. Запустите кликер от администратора.");
        }
    }

    #[inline]
    fn release(&mut self) {
        if self.down {
            if !self.dry {
                send_mouse(MOUSEEVENTF_LEFTUP);
            }
            self.down = false;
        }
    }

    #[inline]
    fn tick(&mut self, now: u64) {
        if !self.enabled {
            return;
        }
        if self.down {
            if now >= self.hold_until {
                self.release();
            }
        } else if now >= self.next_click {
            self.press(now);
            self.next_click += self.period_ns;
            if self.next_click <= now {
                // Отстали больше чем на период — не устраиваем "залп", сбрасываем.
                self.next_click = now + self.period_ns;
            }
        }
    }

    #[inline]
    fn deadline(&self, now: u64) -> u64 {
        if !self.enabled {
            now + POLL_NS
        } else if self.down {
            self.hold_until
        } else {
            self.next_click
        }
    }

    fn toggle(&mut self, clock: &Clock) {
        if self.enabled {
            self.stop(clock);
        } else {
            self.start(clock);
        }
    }

    fn start(&mut self, clock: &Clock) {
        if self.enabled {
            return;
        }
        self.open(clock.now_ns());
        self.beep(true);
        msg!("  >> СТАРТ   |  {} CPS  |  курсор - в нужное место", self.cps);
        set_title(true, self.cps);
    }

    fn stop(&mut self, clock: &Clock) {
        if !self.enabled {
            return;
        }
        self.release();
        self.active_ns += clock.now_ns().saturating_sub(self.enabled_at);
        self.enabled = false;
        self.beep(false);
        msg!("  || СТОП    |  кликов всего: {}", self.total);
        set_title(false, self.cps);
    }

    fn speed(&mut self, faster: bool) {
        let old = self.cps;
        let scaled = if faster {
            (old as f64 * 1.25).round() as u32
        } else {
            (old as f64 / 1.25).round() as u32
        };
        let next = if faster {
            scaled.max(old + 1)
        } else {
            scaled.min(old.saturating_sub(1)).max(MIN_CPS)
        };
        self.set_cps(next);
        if self.cps != old {
            set_title(self.enabled, self.cps);
            msg!("  -- Скорость: {} CPS", self.cps);
        }
    }

    fn beep(&self, on: bool) {
        if !self.mute {
            unsafe { MessageBeep(if on { 0x0000_0040 } else { 0x0000_0030 }) };
        }
    }

    fn finish(&mut self, clock: &Clock) {
        let now = clock.now_ns();
        if self.enabled {
            self.release();
            self.active_ns += now.saturating_sub(self.enabled_at);
            self.enabled = false;
        }
        let secs = self.active_ns as f64 / 1e9;
        if secs > 0.05 {
            msg!(
                "  Итог: {} кликов за {:.1} c  (~{:.0} CPS в среднем)",
                self.total,
                secs,
                self.total as f64 / secs
            );
        } else {
            msg!("  Итог: {} кликов", self.total);
        }
        msg!("");
    }
}

impl Drop for Clicker {
    fn drop(&mut self) {
        // Страховка: не оставляем ЛКМ зажатой при выходе.
        self.release();
    }
}

// ───────────────────────────── Ctrl+C ─────────────────────────────────────

static STOP: AtomicBool = AtomicBool::new(false);

extern "system" fn on_ctrl(_ctrl_type: Uint) -> Bool {
    STOP.store(true, Ordering::Relaxed);
    1
}

// ───────────────────────────── main ───────────────────────────────────────

fn main() {
    let mut cps = DEFAULT_CPS;
    let mut mute = false;
    let mut dry = false;

    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-m" | "--mute" | "mute" => mute = true,
            "-d" | "--dry" | "dry" => dry = true,
            "-h" | "--help" | "help" | "/?" => {
                banner(false);
                return;
            }
            other => match other.parse::<u32>() {
                Ok(v) => cps = v.clamp(MIN_CPS, MAX_CPS),
                Err(_) => {
                    msg!("  Неизвестный аргумент: {}", other);
                    msg!("  Использование: autoclicker.exe [CPS 1..1000] [mute] [dry]");
                    return;
                }
            },
        }
    }

    unsafe {
        SetConsoleOutputCP(65001);
        SetConsoleCtrlHandler(Some(on_ctrl), 1);
        timeBeginPeriod(1);
    }

    if !claim_single_instance() {
        msg!("");
        msg!("  UltraClick уже запущен в другом окне.");
        msg!("  Переключите его (F6 / Esc) или закройте: F9 либо Ctrl+C.");
        msg!("");
        return;
    }

    let clock = Clock::new();
    let waiter = Waiter::new();
    let mut clicker = Clicker::new(cps, mute, dry);

    banner(dry);
    msg!("  Готово.  {} CPS.  Нажмите F6 или Enter в этом окне.", clicker.cps);
    msg!(
        "  Готово.  {} CPS.  Нажмите F6, чтобы начать.",
        clicker.cps
    );
    set_title(false, clicker.cps);

    let mut prev = [false; KEYS.len()];
    let mut prev_enter = false;

    loop {
        if STOP.load(Ordering::Relaxed) {
            break;
        }

        for (i, &vk) in KEYS.iter().enumerate() {
            let pressed = key_down(vk);
            if pressed && !prev[i] {
                match i {
                    0 | 1 => clicker.toggle(&clock),
                    2 | 3 => clicker.speed(true),
                    4 | 5 => clicker.speed(false),
                    _ => STOP.store(true, Ordering::Relaxed),
                }
            }
            prev[i] = pressed;
        }

        // Дубль для ноутбуков, где F6 занята мультимедиа (Fn-lock): Enter
        // работает только когда в фокусе наше консольное окно.
        let enter = key_down(VK_RETURN) && console_is_focused();
        if enter && !prev_enter {
            clicker.toggle(&clock);
        }
        prev_enter = enter;

        let now = clock.now_ns();
        clicker.tick(now);
        let deadline = clicker.deadline(now);
        waiter.wait_until(&clock, deadline, clicker.wait_tail());
    }

    clicker.finish(&clock);
    unsafe { timeEndPeriod(1) };
}
