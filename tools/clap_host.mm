// Un host CLAP mínimo para lo que los validadores no miran: abre la ventana de verdad, le suelta la carpeta de una toma como
// haría el Finder, comprueba que el proyecto la guarda y toca una nota que tiene que caer en su muestra.
//   clang++ -std=c++17 -fobjc-arc -I target/au-build/_deps/clap-wrapper-build/cpm/clap/include -framework Cocoa tools/clap_host.mm -o target/clap_host
//   target/clap_host target/bundled/Toma.clap CARPETA [nota]
#import <Cocoa/Cocoa.h>
#include <clap/clap.h>
#include <dlfcn.h>
#include <objc/runtime.h>
#include <unistd.h>
#include <cmath>
#include <string>
#include <vector>

static bool want_callback = false;
static const void *host_ext(const clap_host_t *, const char *) { return nullptr; }
static void nothing(const clap_host_t *) {}
static void ask(const clap_host_t *) { want_callback = true; }
static const clap_host_t host = {CLAP_VERSION_INIT, nullptr, "clap_host", "", "", "1", host_ext, nothing, nothing, ask};

// Lo que el sistema pasa a la vista al arrastrar.
@interface Drag : NSObject
@property NSPasteboard *draggingPasteboard;
@property NSPoint draggingLocation;
@end
@implementation Drag
- (NSDragOperation)draggingSourceOperationMask { return NSDragOperationCopy; }
@end

static void spin(const clap_plugin_t *p, double s) {
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:s];
    while ([end timeIntervalSinceNow] > 0) {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate dateWithTimeIntervalSinceNow:0.01] inMode:NSDefaultRunLoopMode dequeue:YES];
        if (e) [NSApp sendEvent:e];
        if (want_callback) { want_callback = false; p->on_main_thread(p); }
    }
}
static void click(const clap_plugin_t *p, NSWindow *win, NSView *v, NSPoint at) {
    NSPoint q = [v convertPoint:NSMakePoint(at.x, v.isFlipped ? at.y : v.bounds.size.height - at.y) toView:nil];
    auto ev = [&](NSEventType t) { return [NSEvent mouseEventWithType:t location:q modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:win.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1]; };
    [v mouseMoved:ev(NSEventTypeMouseMoved)]; spin(p, 0.1);
    [v mouseDown:ev(NSEventTypeLeftMouseDown)]; spin(p, 0.1);
    [v mouseUp:ev(NSEventTypeLeftMouseUp)]; spin(p, 1.0);
}
/// El panel de elegir carpeta que esté abierto.
static NSSavePanel *panel() {
    for (NSWindow *w in NSApp.windows) if ([w isKindOfClass:NSSavePanel.class] && w.visible) return (NSSavePanel *)w;
    return nil;
}
/// Lo espera hasta 6 s: es de otro proceso y, con el equipo ocupado, tarda.
static NSSavePanel *wait_panel(const clap_plugin_t *p) {
    for (int k = 0; k < 60 && !panel(); k++) spin(p, 0.1);
    return panel();
}
static int fail(const char *s) { printf("✘ %s\n", s); return 1; }

static int test(int argc, char **argv) { @autoreleasepool {
    if (argc < 3) return fail("uso: clap_host PLUGIN.clap CARPETA [nota]");
    NSBundle *b = [NSBundle bundleWithPath:@(argv[1])];
    void *lib = dlopen(b.executablePath.UTF8String, RTLD_NOW);
    if (!lib) return fail(dlerror());
    auto *entry = (const clap_plugin_entry_t *)dlsym(lib, "clap_entry");
    entry->init(argv[1]);
    auto *fac = (const clap_plugin_factory_t *)entry->get_factory(CLAP_PLUGIN_FACTORY_ID);
    auto *p = fac->create_plugin(fac, &host, fac->get_plugin_descriptor(fac, 0)->id);
    if (!p || !p->init(p)) return fail("no se crea");
    const double sr = 48000;
    p->activate(p, sr, 1, 512);

    auto *gui = (const clap_plugin_gui_t *)p->get_extension(p, CLAP_EXT_GUI);
    uint32_t w = 0, h = 0;
    if (!gui->create(p, CLAP_WINDOW_API_COCOA, false)) return fail("no hay ventana");
    gui->get_size(p, &w, &h);
    NSWindow *win = [[NSWindow alloc] initWithContentRect:NSMakeRect(80, 80, w, h) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    win.releasedWhenClosed = NO;
    clap_window_t cw = {CLAP_WINDOW_API_COCOA, {}};
    cw.cocoa = (__bridge void *)win.contentView;
    gui->set_parent(p, &cw);
    gui->show(p);
    [win orderBack:nil];
    spin(p, 0.5);
    printf("ventana de %u × %u\n", w, h);

    NSView *view = nil;
    NSMutableArray *todo = [win.contentView.subviews mutableCopy];
    while (todo.count) {
        NSView *v = todo.firstObject; [todo removeObjectAtIndex:0];
        if (v.registeredDraggedTypes.count) { view = v; break; }
        [todo addObjectsFromArray:v.subviews];
    }
    if (!view) return fail("ninguna vista acepta archivos");

    // «Elegir carpeta…» con la ventana en primer plano: el panel le quita el foco (en Live esto lo cerraba)
    // con SOLO_PANEL=1 no coge el foco ni enseña nada (para no molestar a quien esté trabajando): solo mira el panel
    const bool quiet = getenv("SOLO_PANEL");
    win.level = NSFloatingWindowLevel; // como las de los plugins en Live
    if (quiet) {
        win.alphaValue = 0;
        method_setImplementation(class_getInstanceMethod(NSSavePanel.class, @selector(setMessage:)), imp_implementationWithBlock(^(NSSavePanel *s, NSString *) { s.alphaValue = 0; }));
    } else [NSApp activateIgnoringOtherApps:YES];
    if (quiet) [win orderFront:nil]; else [win makeKeyAndOrderFront:nil];
    [win makeFirstResponder:view];
    spin(p, 0.5);
    if (!quiet && !win.keyWindow) return fail("la ventana no ha cogido el foco: no se puede probar el panel");
    static int asked = 0;
    // con la ventana tapada el sistema dibuja menos y un clic simulado se puede perder: se repite hasta que pida el panel
    auto press = [&] {
        const int before = asked;
        for (int k = 0; k < 4 && asked == before; k++) click(p, win, view, NSMakePoint(91, 204));
        return asked == before + 1;
    };
    static void (^answer)(NSModalResponse) = nil;
    Method begin = class_getInstanceMethod(NSSavePanel.class, @selector(beginWithCompletionHandler:));
    static void (*real)(id, SEL, id) = (void (*)(id, SEL, id))method_getImplementation(begin);
    method_setImplementation(begin, imp_implementationWithBlock(^(NSSavePanel *s, void (^h)(NSModalResponse)) {
        answer = [h copy];
        asked++;
        real(s, @selector(beginWithCompletionHandler:), h);
    }));
    for (int k = 0; k < 2; k++) {
        if (!press()) return fail("el clic no pide el panel una vez");
        NSSavePanel *s = wait_panel(p);
        if (!s) return fail("el plugin pide el panel, pero no sale");
        if (s.level <= win.level || s.sheetParent) return fail("el panel sale por detrás de la ventana del plugin");
        [s cancel:nil];
        spin(p, 1.0);
        if (panel()) return fail("el panel no se cierra");
    }
    printf("el panel de carpetas se abre por encima de la ventana y se cancela, dos veces\n");

    // y aceptando: la carpeta padre no tiene pistas, pero tiene que quedar elegida
    NSString *parent = [@(argv[2]) stringByDeletingLastPathComponent];
    if (!press()) return fail("el clic no pide el panel una vez");
    NSSavePanel *chosen = wait_panel(p);
    if (!chosen) return fail("el plugin pide el panel, pero no sale");
    // el panel vive en otro proceso y no deja pulsar «Abrir»: se le pone la respuesta y se cierra como aceptado
    NSURL *url = [NSURL fileURLWithPath:parent isDirectory:YES];
    method_setImplementation(class_getInstanceMethod(chosen.class, @selector(URL)), imp_implementationWithBlock(^(id) { return url; }));
    method_setImplementation(class_getInstanceMethod(chosen.class, @selector(URLs)), imp_implementationWithBlock(^(id) { return @[url]; }));
    answer(NSModalResponseOK);
    [chosen orderOut:nil];
    spin(p, 1.5);
    std::string picked;
    clap_ostream_t po = {&picked, [](const clap_ostream_t *s, const void *buf, uint64_t n) -> int64_t { ((std::string *)s->ctx)->append((const char *)buf, n); return n; }};
    ((const clap_plugin_state_t *)p->get_extension(p, CLAP_EXT_STATE))->save(p, &po);
    if (picked.find(parent.UTF8String) == std::string::npos) return fail("lo elegido en el panel no llega al plugin");
    printf("la carpeta elegida en el panel llega al plugin\n");

    Drag *d = [Drag new];
    d.draggingPasteboard = [NSPasteboard pasteboardWithUniqueName];
    [d.draggingPasteboard declareTypes:@[@"NSFilenamesPboardType"] owner:nil];
    [d.draggingPasteboard setPropertyList:@[@(argv[2])] forType:@"NSFilenamesPboardType"];
    d.draggingLocation = NSMakePoint(200, 200);
    id info = d;
    NSDragOperation op = [view draggingEntered:info];
    spin(p, 0.2);
    [view draggingUpdated:info];
    if (op != NSDragOperationCopy || ![view prepareForDragOperation:info] || ![view performDragOperation:info]) return fail("no acepta la carpeta");
    spin(p, 3.0);

    std::string saved;
    clap_ostream_t out = {&saved, [](const clap_ostream_t *s, const void *buf, uint64_t n) -> int64_t { ((std::string *)s->ctx)->append((const char *)buf, n); return n; }};
    ((const clap_plugin_state_t *)p->get_extension(p, CLAP_EXT_STATE))->save(p, &out);
    if (saved.find(argv[2]) == std::string::npos) return fail("el proyecto no guarda la carpeta");
    printf("carpeta soltada y guardada con el proyecto\n");

    // una nota en la muestra 100 del tercer bloque
    auto *lat = (const clap_plugin_latency_t *)p->get_extension(p, CLAP_EXT_LATENCY);
    const uint32_t latency = lat->get(p);
    const int key = argc > 3 ? atoi(argv[3]) : 36;
    static clap_event_note_t note = {{sizeof(note), 100, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_ON, 0}, -1, 0, 0, (int16_t)key, 1.0};
    static bool send = false;
    clap_input_events_t in = {nullptr, [](const clap_input_events_t *) -> uint32_t { return send; }, [](const clap_input_events_t *, uint32_t) -> const clap_event_header_t * { return &note.header; }};
    clap_output_events_t oe = {nullptr, [](const clap_output_events_t *, const clap_event_header_t *) { return true; }};
    std::vector<float> l(512), r(512), all;
    float *ch[2] = {l.data(), r.data()};
    clap_audio_buffer_t ob = {ch, nullptr, 2, 0, 0};
    p->start_processing(p);
    for (int k = 0; k < 40; k++) {
        send = k == 2;
        clap_process_t pr = {k * 512, 512, nullptr, nullptr, &ob, 0, 1, &in, &oe};
        p->process(p, &pr);
        for (int i = 0; i < 512; i++) all.push_back(std::max(std::fabs(l[i]), std::fabs(r[i])));
    }
    p->stop_processing(p);
    float peak = 0; for (float v : all) peak = std::max(peak, v);
    if (peak < 1e-3) return fail("la nota no suena");
    const long due = 2 * 512 + 100 + latency;
    for (long i = 0; i < 2 * 512 + 100; i++) if (all[i] != 0) return fail("suena antes de la nota");
    // el ataque: la primera muestra a menos de 26 dB del pico de sus primeros 10 ms
    float head = 0; for (long i = due; i < due + 480; i++) head = std::max(head, all[i]);
    long at = 0; while (all[at] < head * 0.05f) at++;
    printf("latencia %u muestras; pico %.1f dBFS; el ataque cae a %+ld muestras de la nota\n", latency, 20 * std::log10(peak), at - due);

    gui->destroy(p);
    spin(p, 0.2);
    p->deactivate(p); p->destroy(p); entry->deinit();
    if (std::labs(at - due) > 48) return fail("el ataque no cae en la nota");
    printf("✔ todo bien\n");
    return 0;
} }

// Todo corre dentro de `NSApp run`, como en un DAW. Desde un temporizador y no desde la cola principal, que no es reentrante:
// el plugin la usa para abrir el panel.
int main(int argc, char **argv) {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:NO block:^(NSTimer *) {
        // AppKit se traga las excepciones y la prueba no acabaría nunca
        @try { exit(test(argc, argv)); } @catch (NSException *e) { printf("✘ %s\n", e.description.UTF8String); exit(1); }
    }];
    alarm(40);
    [NSApp run];
}
