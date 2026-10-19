//! Diagnostico UIKit para a IPA do Roblox fornecida. Nao implementa preditor.
//! Usa somente ABI C e mensagens Objective-C de APIs publicas do sistema.
//! Compilacao cruzada sem SDK Apple: a execucao real ainda precisa ser testada.
#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]

use core::ffi::{CStr, c_char, c_void};
use core::fmt::{self, Write};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

type Obj = *mut c_void;
type Sel = *mut c_void;
type Class = *mut c_void;
const CAPACITY: usize = 16_384;
const TAG: isize = 0x42544454;
mod ui_layout;
use ui_layout::{Insets, Rect, collapsed_frame, panel_layout};
mod runtime_catalog;

unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra: usize) -> Class;
    fn objc_registerClassPair(class: Class);
    fn class_addMethod(
        class: Class,
        selector: Sel,
        implementation: *const c_void,
        types: *const c_char,
    ) -> bool;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> Obj;
    fn objc_autoreleasePoolPop(pool: Obj);
    fn objc_copyClassList(count: *mut u32) -> *mut Class;
    fn class_getName(class: Class) -> *const c_char;
    fn class_getImageName(class: Class) -> *const c_char;
    fn class_copyMethodList(class: Class, count: *mut u32) -> *mut *mut c_void;
    fn method_getName(method: *mut c_void) -> Sel;
    fn method_getTypeEncoding(method: *mut c_void) -> *const c_char;
    fn class_copyIvarList(class: Class, count: *mut u32) -> *mut *mut c_void;
    fn ivar_getName(ivar: *mut c_void) -> *const c_char;
    fn ivar_getTypeEncoding(ivar: *mut c_void) -> *const c_char;
    fn ivar_getOffset(ivar: *mut c_void) -> isize;
    fn sel_getName(selector: Sel) -> *const c_char;
    fn object_getClass(object: Obj) -> Class;
    fn free(pointer: *mut c_void);
    fn malloc(size: usize) -> Obj;
    fn abort() -> !;
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(when: u64, queue: Obj, context: Obj, work: unsafe extern "C" fn(Obj));
    static _dispatch_main_q: u8;
    fn _dyld_image_count() -> u32;
    fn _dyld_get_image_name(index: u32) -> *const c_char;
}

// Cada chamada fornece o prototipo completo de objc_msgSend. Isso e essencial
// para o ABI arm64, especialmente argumentos CGFloat/CGRect.
macro_rules! msg {
    ($receiver:expr, $selector:expr => $return_type:ty $(, $argument:expr => $argument_type:ty)*) => {{
        let call: unsafe extern "C" fn(Obj, Sel $(, $argument_type)*) -> $return_type =
            core::mem::transmute(objc_msgSend as *const ());
        call($receiver, sel_registerName($selector.as_ptr()) $(, $argument)*)
    }};
}

static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
static TARGET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static OVERLAY: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static BUTTON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static PANEL: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TITLE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TEXT_VIEW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static CLOSE_BUTTON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static COPY_BUTTON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SHARE_BUTTON: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static REPORT_TEXT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static MAIN_WINDOW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static GENERATION: AtomicUsize = AtomicUsize::new(0);

struct Report {
    bytes: [u8; CAPACITY],
    len: usize,
}

// Trabalho alocado uma vez por coleta e consumido em lotes na fila principal.
// A lista e liberada tambem quando Fechar cancela uma coleta ainda pendente.
struct Census {
    report: Report,
    classes: *mut Class,
    total: u32,
    cursor: usize,
    module_classes: usize,
    matching_classes: usize,
    listed: usize,
    metadata_truncated: bool,
    generation: usize,
}
impl Report {
    fn new() -> Self {
        Self {
            bytes: [0; CAPACITY],
            len: 0,
        }
    }
    fn as_c_ptr(&mut self) -> *const c_char {
        self.bytes[self.len] = 0;
        self.bytes.as_ptr().cast()
    }
}
impl Write for Report {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let mut n = text.len().min(CAPACITY - 1 - self.len);
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        self.bytes[self.len..self.len + n].copy_from_slice(&text.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

unsafe fn text<'a>(pointer: *const c_char) -> &'a str {
    if pointer.is_null() {
        return "<nil>";
    }
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .unwrap_or("<non-UTF8>")
}
unsafe fn nsstring(value: &CStr) -> Obj {
    unsafe {
        msg!(objc_getClass(c"NSString".as_ptr()), c"stringWithUTF8String:" => Obj,
        value.as_ptr() => *const c_char)
    }
}
unsafe fn responds(object: Obj, name: &CStr) -> bool {
    !object.is_null()
        && unsafe {
            msg!(object, c"respondsToSelector:" => bool,
        sel_registerName(name.as_ptr()) => Sel)
        }
}
unsafe fn ns_text<'a>(object: Obj) -> &'a str {
    if !unsafe { responds(object, c"UTF8String") } {
        return "<unavailable>";
    }
    unsafe { text(msg!(object, c"UTF8String" => *const c_char)) }
}
unsafe fn info(key: &CStr) -> Obj {
    unsafe {
        let bundle = msg!(objc_getClass(c"NSBundle".as_ptr()), c"mainBundle" => Obj);
        msg!(bundle, c"objectForInfoDictionaryKey:" => Obj, nsstring(key) => Obj)
    }
}

unsafe fn select_window(windows: Obj) -> Obj {
    if windows.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let count = msg!(windows, c"count" => usize).min(32);
        let mut fallback: Obj = ptr::null_mut();
        let mut normal: Obj = ptr::null_mut();
        for i in 0..count {
            let window = msg!(windows, c"objectAtIndex:" => Obj, i => usize);
            if window == OVERLAY.load(Ordering::Relaxed) {
                continue;
            }
            if msg!(window, c"isHidden" => bool) {
                continue;
            }
            let root = msg!(window, c"rootViewController" => Obj);
            if root.is_null() {
                continue;
            }
            if msg!(window, c"isKeyWindow" => bool) {
                return window;
            }
            let level = msg!(window, c"windowLevel" => f64);
            if level == 0.0 {
                normal = window;
            }
            if fallback.is_null() {
                fallback = window;
            }
        }
        if normal.is_null() { fallback } else { normal }
    }
}

unsafe fn active_window() -> Obj {
    unsafe {
        let app = msg!(objc_getClass(c"UIApplication".as_ptr()), c"sharedApplication" => Obj);
        if responds(app, c"connectedScenes") {
            let scenes = msg!(msg!(app, c"connectedScenes" => Obj), c"allObjects" => Obj);
            let count = msg!(scenes, c"count" => usize).min(16);
            for i in 0..count {
                let scene = msg!(scenes, c"objectAtIndex:" => Obj, i => usize);
                if !responds(scene, c"windows") || msg!(scene, c"activationState" => isize) != 0 {
                    continue;
                }
                let window = select_window(msg!(scene, c"windows" => Obj));
                if !window.is_null() {
                    return window;
                }
            }
        }
        select_window(msg!(app, c"windows" => Obj))
    }
}

// Apenas a hierarquia UIKit visivel; nao le textos, nomes de jogadores ou dados da experiencia.
unsafe fn write_visible_interface(report: &mut Report, window: Obj) {
    unsafe {
        let _ = writeln!(report, "\nVisible controller chain (UIKit only):");
        let mut controller = msg!(window, c"rootViewController" => Obj);
        for _ in 0..12 {
            if controller.is_null() {
                break;
            }
            let name =
                runtime_catalog::short_name(text(class_getName(object_getClass(controller))), 160);
            let _ = writeln!(report, "  {name}");
            let presented = msg!(controller, c"presentedViewController" => Obj);
            let next = if !presented.is_null() {
                presented
            } else if responds(controller, c"visibleViewController") {
                msg!(controller, c"visibleViewController" => Obj)
            } else if responds(controller, c"selectedViewController") {
                msg!(controller, c"selectedViewController" => Obj)
            } else {
                ptr::null_mut()
            };
            if next.is_null() || next == controller {
                break;
            }
            controller = next;
        }
        let _ = writeln!(report, "Visible app/render view classes (no view text):");
        let root = if responds(controller, c"viewIfLoaded") {
            msg!(controller, c"viewIfLoaded" => Obj)
        } else {
            ptr::null_mut()
        };
        if root.is_null() {
            let _ = writeln!(report, "  [visible controller view unavailable]");
            return;
        }
        let mut pending = [(ptr::null_mut::<c_void>(), 0u8); 64];
        pending[0] = (root, 0);
        let mut count = 1;
        let mut examined = 0;
        let mut listed = 0;
        let mut clipped = false;
        while count > 0 && examined < 128 {
            count -= 1;
            let (view, depth) = pending[count];
            examined += 1;
            let class = object_getClass(view);
            let name = text(class_getName(class));
            let layer = msg!(view, c"layer" => Obj);
            let layer_name = text(class_getName(object_getClass(layer)));
            let own = runtime_catalog::is_roblox_image(text(class_getImageName(class)));
            if own || layer_name == "CAMetalLayer" || layer_name == "CAEAGLLayer" {
                if listed < 12 {
                    let _ = writeln!(
                        report,
                        "  depth {depth}: {} | layer {}",
                        runtime_catalog::short_name(name, 160),
                        runtime_catalog::short_name(layer_name, 120)
                    );
                    listed += 1;
                } else {
                    clipped = true;
                }
            }
            let children = msg!(view, c"subviews" => Obj);
            let child_count = msg!(children, c"count" => usize);
            if depth >= 10 {
                clipped |= child_count > 0;
                continue;
            }
            let take = child_count.min(16).min(pending.len() - count);
            clipped |= take < child_count;
            for i in 0..take {
                pending[count] = (
                    msg!(children, c"objectAtIndex:" => Obj, i => usize),
                    depth + 1,
                );
                count += 1;
            }
        }
        let _ = writeln!(
            report,
            "View nodes examined: {examined}; view sample truncated: {}",
            clipped || count > 0
        );
    }
}

unsafe fn write_report(report: &mut Report, window: Obj) {
    unsafe {
        let _ = writeln!(report, "Beatball Native Diagnostics 0.4\n");
        let _ = writeln!(report, "Trajectory adapter: NOT IMPLEMENTED");
        let _ = writeln!(report, "Place selected by operator: 105452889569708");
        let _ = writeln!(report, "Place was NOT detected by this module.\n");
        let source = if window == OVERLAY.load(Ordering::Relaxed) {
            "diagnostic overlay fallback (application window unavailable)"
        } else {
            "application window"
        };
        let _ = writeln!(report, "Window source: {source}");
        let _ = writeln!(report, "Bundle: {}", ns_text(info(c"CFBundleIdentifier")));
        let _ = writeln!(
            report,
            "Version: {}",
            ns_text(info(c"CFBundleShortVersionString"))
        );
        let _ = writeln!(report, "Build: {}", ns_text(info(c"CFBundleVersion")));
        let device = msg!(objc_getClass(c"UIDevice".as_ptr()), c"currentDevice" => Obj);
        let _ = writeln!(
            report,
            "iOS: {}",
            ns_text(msg!(device, c"systemVersion" => Obj))
        );
        let bounds = msg!(window, c"bounds" => Rect);
        let _ = writeln!(
            report,
            "Window points: {:.0} x {:.0}",
            bounds.size.width, bounds.size.height
        );
        let _ = writeln!(
            report,
            "Window class: {}",
            text(class_getName(object_getClass(window)))
        );
        let _ = writeln!(
            report,
            "Root class: {}",
            text(class_getName(object_getClass(
                msg!(window, c"rootViewController" => Obj)
            )))
        );

        write_visible_interface(report, window);

        // Somente nomes dos modulos Roblox; nao exporta enderecos nem caminhos do container.
        let _ = writeln!(report, "\nLoaded Roblox images:");
        let image_count = _dyld_image_count().min(8192);
        let mut printed = 0;
        for i in 0..image_count {
            let name = text(_dyld_get_image_name(i));
            if name.contains("Roblox") || name.contains("BeatballDiagnostics") {
                let filename = name.rsplit('/').next().unwrap_or(name);
                let _ = writeln!(report, "  {filename}");
                printed += 1;
                if printed >= 24 {
                    break;
                }
            }
        }
    }
}

unsafe fn publish_report(report: &mut Report) {
    unsafe {
        let _ = writeln!(
            report,
            "\nNot collected: account, credentials, chat, screenshots, memory dumps."
        );
        let _ = writeln!(
            report,
            "No ball/wall/camera adapter has been resolved or called."
        );
        let value = msg!(objc_getClass(c"NSString".as_ptr()), c"stringWithUTF8String:" => Obj,
            report.as_c_ptr() => *const c_char);
        if !value.is_null() {
            let retained = msg!(value, c"retain" => Obj);
            let old = REPORT_TEXT.swap(retained, Ordering::Relaxed);
            msg!(old, c"release" => ());
            msg!(TEXT_VIEW.load(Ordering::Relaxed), c"setText:" => (), value => Obj);
            msg!(COPY_BUTTON.load(Ordering::Relaxed), c"setEnabled:" => (), true => bool);
            msg!(SHARE_BUTTON.load(Ordering::Relaxed), c"setEnabled:" => (), true => bool);
        }
    }
}

unsafe extern "C" fn census_step(context: Obj) {
    unsafe {
        let job = &mut *context.cast::<Census>();
        if GENERATION.load(Ordering::Relaxed) != job.generation {
            free(job.classes.cast());
            free(context);
            return;
        }
        let pool = objc_autoreleasePoolPush();
        let limit = runtime_catalog::scan_limit(job.total);
        let end = (job.cursor + runtime_catalog::BATCH_SIZE).min(limit);
        while job.cursor < end {
            let class = *job.classes.add(job.cursor);
            job.cursor += 1;
            if !runtime_catalog::is_roblox_image(text(class_getImageName(class))) {
                continue;
            }
            job.module_classes += 1;
            let name = text(class_getName(class));
            if !runtime_catalog::wanted_class(name) {
                continue;
            }
            job.matching_classes += 1;
            if job.listed >= runtime_catalog::MAX_LISTED {
                continue;
            }
            if job.report.len >= CAPACITY - 2048 {
                job.metadata_truncated = true;
                continue;
            }
            let _ = writeln!(job.report, "  {}", runtime_catalog::short_name(name, 160));
            let mut method_count = 0;
            let methods = class_copyMethodList(class, &mut method_count);
            if !methods.is_null() {
                let mut listed = 0;
                // O prefixo e limitado; a classe inteira nao e descartada por exceder o limite.
                let examined = method_count.min(512);
                for j in 0..examined as usize {
                    let selector = text(sel_getName(method_getName(*methods.add(j))));
                    if runtime_catalog::wanted_method(selector) {
                        if job.report.len >= CAPACITY - 2048 {
                            job.metadata_truncated = true;
                            break;
                        }
                        let signature = text(method_getTypeEncoding(*methods.add(j)));
                        let _ = writeln!(
                            job.report,
                            "    {} | types {}",
                            runtime_catalog::short_name(selector, 96),
                            runtime_catalog::short_name(signature, 128)
                        );
                        listed += 1;
                        if listed >= 6 {
                            break;
                        }
                    }
                }
                if method_count > examined {
                    let _ = writeln!(
                        job.report,
                        "    [method scan limit {examined}/{method_count}]"
                    );
                }
            } else {
                let _ = writeln!(
                    job.report,
                    "    [method list unavailable or empty: {method_count}]"
                );
            }
            free(methods.cast());
            let mut ivar_count = 0;
            let ivars = class_copyIvarList(class, &mut ivar_count);
            if !ivars.is_null() {
                let mut listed = 0;
                for j in 0..ivar_count.min(64) as usize {
                    let ivar = *ivars.add(j);
                    let name = text(ivar_getName(ivar));
                    if !runtime_catalog::wanted_ivar(name) {
                        continue;
                    }
                    if job.report.len >= CAPACITY - 2048 {
                        job.metadata_truncated = true;
                        break;
                    }
                    let _ = writeln!(
                        job.report,
                        "    ivar {} | type {} | byte offset {} (metadata only)",
                        runtime_catalog::short_name(name, 96),
                        runtime_catalog::short_name(text(ivar_getTypeEncoding(ivar)), 128),
                        ivar_getOffset(ivar)
                    );
                    listed += 1;
                    if listed >= 4 {
                        break;
                    }
                }
            }
            free(ivars.cast());
            job.listed += 1;
        }
        if job.cursor < limit {
            // Devolve o controle ao run loop entre os lotes; nao acumula callbacks.
            dispatch_after_f(
                dispatch_time(0, 2_000_000),
                ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                context,
                census_step,
            );
        } else {
            let _ = writeln!(job.report, "Classes examined: {}/{}", job.cursor, job.total);
            let _ = writeln!(
                job.report,
                "Roblox image classes in examined prefix: {}",
                job.module_classes
            );
            let _ = writeln!(
                job.report,
                "Name matches in examined prefix: {}",
                job.matching_classes
            );
            let _ = writeln!(
                job.report,
                "Matching classes listed: {} (limit {})",
                job.listed,
                runtime_catalog::MAX_LISTED
            );
            let _ = writeln!(
                job.report,
                "Runtime scan truncated: {}",
                job.cursor < job.total as usize
            );
            let _ = writeln!(
                job.report,
                "Metadata rows truncated by text budget: {}",
                job.metadata_truncated
            );
            publish_report(&mut job.report);
            free(job.classes.cast());
            free(context);
        }
        objc_autoreleasePoolPop(pool);
    }
}

// O painel pertence a nossa janela. Abrir o diagnostico nao depende de descobrir
// qual UIViewController privado do Roblox esta apto a apresentar um modal.
unsafe fn child(class: &CStr, parent: Obj) -> Obj {
    unsafe {
        let view = msg!(objc_getClass(class.as_ptr()), c"new" => Obj);
        msg!(parent, c"addSubview:" => (), view => Obj);
        msg!(view, c"release" => ()); // parent agora mantem a referencia
        view
    }
}

unsafe fn panel_button(parent: Obj, title: &CStr, action: &CStr) -> Obj {
    unsafe {
        let button =
            msg!(objc_getClass(c"UIButton".as_ptr()), c"buttonWithType:" => Obj, 0isize => isize);
        msg!(button, c"setTitle:forState:" => (), nsstring(title) => Obj, 0usize => usize);
        let color = msg!(objc_getClass(c"UIColor".as_ptr()), c"colorWithRed:green:blue:alpha:" => Obj,
            0.05f64 => f64, 0.4f64 => f64, 0.5f64 => f64, 1.0f64 => f64);
        msg!(button, c"setBackgroundColor:" => (), color => Obj);
        msg!(msg!(button, c"layer" => Obj), c"setCornerRadius:" => (), 8.0f64 => f64);
        msg!(button, c"addTarget:action:forControlEvents:" => (), TARGET.load(Ordering::Relaxed) => Obj,
            sel_registerName(action.as_ptr()) => Sel, 64usize => usize);
        msg!(parent, c"addSubview:" => (), button => Obj);
        button
    }
}

unsafe fn ensure_panel(root_view: Obj) {
    unsafe {
        if !PANEL.load(Ordering::Relaxed).is_null() {
            return;
        }
        let panel = child(c"UIView", root_view);
        let background = msg!(objc_getClass(c"UIColor".as_ptr()), c"colorWithRed:green:blue:alpha:" => Obj,
            0.08f64 => f64, 0.09f64 => f64, 0.12f64 => f64, 1.0f64 => f64);
        let white = msg!(objc_getClass(c"UIColor".as_ptr()), c"whiteColor" => Obj);
        msg!(panel, c"setBackgroundColor:" => (), background => Obj);
        msg!(msg!(panel, c"layer" => Obj), c"setCornerRadius:" => (), 12.0f64 => f64);
        let title = child(c"UILabel", panel);
        msg!(title, c"setText:" => (), nsstring(c"Diagnostico BT4") => Obj);
        msg!(title, c"setTextColor:" => (), white => Obj);
        let text_view = child(c"UITextView", panel);
        msg!(text_view, c"setEditable:" => (), false => bool);
        msg!(text_view, c"setSelectable:" => (), true => bool);
        msg!(text_view, c"setScrollEnabled:" => (), true => bool);
        msg!(text_view, c"setTextColor:" => (), white => Obj);
        msg!(text_view, c"setBackgroundColor:" => (), background => Obj);
        let font = msg!(objc_getClass(c"UIFont".as_ptr()), c"monospacedSystemFontOfSize:weight:" => Obj,
            12.0f64 => f64, 0.0f64 => f64);
        msg!(text_view, c"setFont:" => (), font => Obj);
        TITLE.store(title, Ordering::Relaxed);
        TEXT_VIEW.store(text_view, Ordering::Relaxed);
        CLOSE_BUTTON.store(
            panel_button(panel, c"Fechar", c"closeDiagnostics:"),
            Ordering::Relaxed,
        );
        COPY_BUTTON.store(
            panel_button(panel, c"Copiar", c"copyDiagnostics:"),
            Ordering::Relaxed,
        );
        SHARE_BUTTON.store(
            panel_button(panel, c"Compartilhar", c"shareDiagnostics:"),
            Ordering::Relaxed,
        );
        PANEL.store(panel, Ordering::Relaxed);
    }
}

unsafe extern "C" fn generate_report(context: Obj) {
    unsafe {
        if GENERATION.load(Ordering::Relaxed) != context as usize {
            return;
        }
        let pool = objc_autoreleasePoolPush();
        let main = MAIN_WINDOW.load(Ordering::Relaxed);
        let window = if main.is_null() {
            OVERLAY.load(Ordering::Relaxed)
        } else {
            main
        };
        if !window.is_null() {
            let mut report = Report::new();
            write_report(&mut report, window);
            let _ = writeln!(report, "\nSelected app class/method NAMES (no values):");
            let mut total = 0;
            let classes = objc_copyClassList(&mut total);
            let _ = writeln!(report, "Runtime class count returned: {total}");
            if classes.is_null() {
                let _ = writeln!(report, "Class list status: NULL (no scan performed)");
                publish_report(&mut report);
            } else {
                let allocation = malloc(core::mem::size_of::<Census>());
                if allocation.is_null() {
                    free(classes.cast());
                    let _ = writeln!(
                        report,
                        "Class list status: allocation failed (no scan performed)"
                    );
                    publish_report(&mut report);
                } else {
                    let _ = writeln!(
                        report,
                        "Class list status: available; scan limit {}",
                        runtime_catalog::scan_limit(total)
                    );
                    allocation.cast::<Census>().write(Census {
                        report,
                        classes,
                        total,
                        cursor: 0,
                        module_classes: 0,
                        matching_classes: 0,
                        listed: 0,
                        metadata_truncated: false,
                        generation: context as usize,
                    });
                    dispatch_after_f(
                        dispatch_time(0, 2_000_000),
                        ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                        allocation,
                        census_step,
                    );
                }
            }
        } else {
            msg!(TEXT_VIEW.load(Ordering::Relaxed), c"setText:" => (),
                nsstring(c"Janela do Roblox indisponivel. Feche e abra o painel novamente.") => Obj);
        }
        objc_autoreleasePoolPop(pool);
    }
}

unsafe extern "C" fn open_panel(_target: Obj, _selector: Sel, _sender: Obj) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let window = active_window();
        let overlay = OVERLAY.load(Ordering::Relaxed);
        if !overlay.is_null() {
            let scene = msg!(overlay, c"windowScene" => Obj);
            let frame = if scene.is_null() {
                msg!(msg!(objc_getClass(c"UIScreen".as_ptr()), c"mainScreen" => Obj), c"bounds" => Rect)
            } else {
                msg!(msg!(scene, c"coordinateSpace" => Obj), c"bounds" => Rect)
            };
            msg!(overlay, c"setFrame:" => (), frame => Rect);
            let root_view = msg!(msg!(overlay, c"rootViewController" => Obj), c"view" => Obj);
            let bounds = msg!(overlay, c"bounds" => Rect);
            msg!(root_view, c"setFrame:" => (), bounds => Rect);
            let safe_source = if window.is_null() { overlay } else { window };
            let safe = msg!(safe_source, c"safeAreaInsets" => Insets);
            if let Some(layout) = panel_layout(bounds, safe) {
                let retained_window = msg!(window, c"retain" => Obj);
                let old_window = MAIN_WINDOW.swap(retained_window, Ordering::Relaxed);
                msg!(old_window, c"release" => ());
                ensure_panel(root_view);
                msg!(PANEL.load(Ordering::Relaxed), c"setFrame:" => (), layout.panel => Rect);
                msg!(TITLE.load(Ordering::Relaxed), c"setFrame:" => (), layout.title => Rect);
                msg!(TEXT_VIEW.load(Ordering::Relaxed), c"setFrame:" => (), layout.text => Rect);
                msg!(CLOSE_BUTTON.load(Ordering::Relaxed), c"setFrame:" => (), layout.close => Rect);
                msg!(COPY_BUTTON.load(Ordering::Relaxed), c"setFrame:" => (), layout.copy => Rect);
                msg!(SHARE_BUTTON.load(Ordering::Relaxed), c"setFrame:" => (), layout.share => Rect);
                msg!(PANEL.load(Ordering::Relaxed), c"setHidden:" => (), false => bool);
                msg!(BUTTON.load(Ordering::Relaxed), c"setHidden:" => (), true => bool);
                let dim = msg!(objc_getClass(c"UIColor".as_ptr()), c"colorWithWhite:alpha:" => Obj,
                    0.0f64 => f64, 0.82f64 => f64);
                msg!(root_view, c"setBackgroundColor:" => (), dim => Obj);
                msg!(COPY_BUTTON.load(Ordering::Relaxed), c"setTitle:forState:" => (), nsstring(c"Copiar") => Obj, 0usize => usize);
                msg!(COPY_BUTTON.load(Ordering::Relaxed), c"setEnabled:" => (), false => bool);
                msg!(SHARE_BUTTON.load(Ordering::Relaxed), c"setEnabled:" => (), false => bool);
                msg!(TEXT_VIEW.load(Ordering::Relaxed), c"setText:" => (), nsstring(c"Coletando diagnostico...") => Obj);
                let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
                // Deixa UIKit exibir o painel antes da enumeracao de metadados.
                dispatch_after_f(
                    dispatch_time(0, 30_000_000),
                    ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                    generation as Obj,
                    generate_report,
                );
            } else {
                msg!(overlay, c"setFrame:" => (), collapsed_frame() => Rect);
                msg!(root_view, c"setFrame:" => (), msg!(overlay, c"bounds" => Rect) => Rect);
                msg!(BUTTON.load(Ordering::Relaxed), c"setTitle:forState:" => (), nsstring(c"BT!") => Obj, 0usize => usize);
            }
        }
        objc_autoreleasePoolPop(pool);
    }
}

unsafe extern "C" fn initial_panel(_context: Obj) {
    unsafe {
        // Abre uma vez sem depender do evento de toque que falhou na versao 0.1.
        if PANEL.load(Ordering::Relaxed).is_null() {
            open_panel(ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        }
    }
}

unsafe extern "C" fn close_panel(_target: Obj, _selector: Sel, _sender: Obj) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        GENERATION.fetch_add(1, Ordering::Relaxed); // cancela coleta ainda enfileirada
        let overlay = OVERLAY.load(Ordering::Relaxed);
        msg!(PANEL.load(Ordering::Relaxed), c"setHidden:" => (), true => bool);
        msg!(overlay, c"setFrame:" => (), collapsed_frame() => Rect);
        let view = msg!(msg!(overlay, c"rootViewController" => Obj), c"view" => Obj);
        msg!(view, c"setFrame:" => (), msg!(overlay, c"bounds" => Rect) => Rect);
        msg!(view, c"setBackgroundColor:" => (), msg!(objc_getClass(c"UIColor".as_ptr()), c"clearColor" => Obj) => Obj);
        msg!(BUTTON.load(Ordering::Relaxed), c"setHidden:" => (), false => bool);
        let main = MAIN_WINDOW.swap(ptr::null_mut(), Ordering::Relaxed);
        if !main.is_null() {
            msg!(main, c"makeKeyWindow" => ());
            msg!(main, c"release" => ());
        }
        objc_autoreleasePoolPop(pool);
    }
}

unsafe extern "C" fn copy_report(_target: Obj, _selector: Sel, _sender: Obj) {
    unsafe {
        let value = REPORT_TEXT.load(Ordering::Relaxed);
        if value.is_null() {
            return;
        }
        let pool = objc_autoreleasePoolPush();
        let pasteboard = msg!(objc_getClass(c"UIPasteboard".as_ptr()), c"generalPasteboard" => Obj);
        msg!(pasteboard, c"setString:" => (), value => Obj);
        msg!(COPY_BUTTON.load(Ordering::Relaxed), c"setTitle:forState:" => (), nsstring(c"Copiado") => Obj, 0usize => usize);
        objc_autoreleasePoolPop(pool);
    }
}

unsafe extern "C" fn share_report(_target: Obj, _selector: Sel, _sender: Obj) {
    unsafe {
        let value = REPORT_TEXT.load(Ordering::Relaxed);
        if value.is_null() {
            return;
        }
        let pool = objc_autoreleasePoolPush();
        let overlay = OVERLAY.load(Ordering::Relaxed);
        let controller = msg!(overlay, c"rootViewController" => Obj);
        if !msg!(controller, c"presentedViewController" => Obj).is_null() {
            objc_autoreleasePoolPop(pool);
            return;
        }
        let items = [value];
        let array = msg!(objc_getClass(c"NSArray".as_ptr()), c"arrayWithObjects:count:" => Obj,
            items.as_ptr() => *const Obj, 1usize => usize);
        let sheet = msg!(msg!(objc_getClass(c"UIActivityViewController".as_ptr()), c"alloc" => Obj),
            c"initWithActivityItems:applicationActivities:" => Obj, array => Obj, ptr::null_mut::<c_void>() => Obj);
        let popover = msg!(sheet, c"popoverPresentationController" => Obj);
        if !popover.is_null() {
            let source = SHARE_BUTTON.load(Ordering::Relaxed);
            msg!(popover, c"setSourceView:" => (), source => Obj);
            msg!(popover, c"setSourceRect:" => (), msg!(source, c"bounds" => Rect) => Rect);
        }
        msg!(controller, c"presentViewController:animated:completion:" => (),
            sheet => Obj, true => bool, ptr::null_mut::<c_void>() => Obj);
        msg!(sheet, c"release" => ());
        objc_autoreleasePoolPop(pool);
    }
}

unsafe extern "C" fn attach(_context: Obj) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        // ESign pode alterar o bundle identifier; o nome do executavel permanece.
        let executable = ns_text(info(c"CFBundleExecutable"));
        if executable != "Roblox" {
            objc_autoreleasePoolPop(pool);
            return;
        }
        let window = active_window();
        if window.is_null() {
            if ATTEMPTS.fetch_add(1, Ordering::Relaxed) < 15 {
                dispatch_after_f(
                    dispatch_time(0, 2_000_000_000),
                    ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                    ptr::null_mut(),
                    attach,
                );
            }
            objc_autoreleasePoolPop(pool);
            return;
        }
        if OVERLAY.load(Ordering::Relaxed).is_null() {
            let mut class = objc_getClass(c"BTDiagnosticsTarget_04".as_ptr());
            if class.is_null() {
                class = objc_allocateClassPair(
                    objc_getClass(c"NSObject".as_ptr()),
                    c"BTDiagnosticsTarget_04".as_ptr(),
                    0,
                );
                if class.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return;
                }
                let actions = [
                    (c"openDiagnostics:", open_panel as *const c_void),
                    (c"closeDiagnostics:", close_panel as *const c_void),
                    (c"copyDiagnostics:", copy_report as *const c_void),
                    (c"shareDiagnostics:", share_report as *const c_void),
                ];
                for (selector, implementation) in actions {
                    if !class_addMethod(
                        class,
                        sel_registerName(selector.as_ptr()),
                        implementation,
                        c"v@:@".as_ptr(),
                    ) {
                        objc_autoreleasePoolPop(pool);
                        return;
                    }
                }
                objc_registerClassPair(class);
            }
            let mut target = TARGET.load(Ordering::Relaxed);
            if target.is_null() {
                target = msg!(class, c"new" => Obj);
                TARGET.store(target, Ordering::Relaxed); // retido durante a vida do processo
            }
            let button = msg!(objc_getClass(c"UIButton".as_ptr()), c"buttonWithType:" => Obj, 0isize => isize);
            let frame = collapsed_frame();
            // Janela limitada ao botao: nao toma foco nem cobre os controles do jogo.
            let allocated = msg!(objc_getClass(c"UIWindow".as_ptr()), c"alloc" => Obj);
            let scene = msg!(window, c"windowScene" => Obj);
            let overlay = if !scene.is_null() {
                msg!(allocated, c"initWithWindowScene:" => Obj, scene => Obj)
            } else {
                msg!(allocated, c"initWithFrame:" => Obj, frame => Rect)
            };
            msg!(overlay, c"setFrame:" => (), frame => Rect);
            msg!(overlay, c"setWindowLevel:" => (), 2001.0f64 => f64);
            let root = msg!(objc_getClass(c"UIViewController".as_ptr()), c"new" => Obj);
            let clear = msg!(objc_getClass(c"UIColor".as_ptr()), c"clearColor" => Obj);
            msg!(overlay, c"setRootViewController:" => (), root => Obj);
            msg!(overlay, c"setBackgroundColor:" => (), clear => Obj);
            let view = msg!(root, c"view" => Obj);
            msg!(view, c"setBackgroundColor:" => (), clear => Obj);
            let button_frame = Rect {
                origin: ui_layout::Point { x: 0.0, y: 0.0 },
                size: frame.size,
            };
            msg!(button, c"setFrame:" => (), button_frame => Rect);
            msg!(button, c"setTag:" => (), TAG => isize);
            msg!(button, c"setTitle:forState:" => (), nsstring(c"BT4") => Obj, 0usize => usize);
            msg!(button, c"setAccessibilityLabel:" => (), nsstring(c"Abrir painel de diagnostico BT4") => Obj);
            let color = msg!(objc_getClass(c"UIColor".as_ptr()), c"colorWithRed:green:blue:alpha:" => Obj,
                0.05f64 => f64, 0.4f64 => f64, 0.5f64 => f64, 0.95f64 => f64);
            msg!(button, c"setBackgroundColor:" => (), color => Obj);
            msg!(msg!(button, c"layer" => Obj), c"setCornerRadius:" => (), 12.0f64 => f64);
            msg!(button, c"addTarget:action:forControlEvents:" => (), target => Obj,
                sel_registerName(c"openDiagnostics:".as_ptr()) => Sel, 64usize => usize);
            BUTTON.store(button, Ordering::Relaxed);
            msg!(view, c"addSubview:" => (), button => Obj);
            msg!(root, c"release" => ());
            OVERLAY.store(overlay, Ordering::Relaxed); // +1 de alloc/init, sem makeKeyWindow
            msg!(overlay, c"setHidden:" => (), false => bool);
            dispatch_after_f(
                dispatch_time(0, 500_000_000),
                ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                ptr::null_mut(),
                initial_panel,
            );
        }
        objc_autoreleasePoolPop(pool);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn BTDiagnosticsInitialize() {
    unsafe {
        dispatch_after_f(
            dispatch_time(0, 2_000_000_000),
            ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
            ptr::null_mut(),
            attach,
        );
    }
}

#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static INITIALIZER: unsafe extern "C" fn() = BTDiagnosticsInitialize;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { abort() }
}

// libcore precompilada pode manter referencia a uma personalidade de unwind.
// O modulo inteiro e panic=abort: uma tentativa excepcional de unwind termina
// o processo, em vez de deixar um simbolo Rust impossivel de resolver no iOS.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_eh_personality() -> ! {
    unsafe { abort() }
}
