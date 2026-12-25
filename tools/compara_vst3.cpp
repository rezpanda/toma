// Host VST3 mínimo: compara dos .vst3 (antiguo y nuevo) sin instalarlos ni abrir un DAW. Toma es un instrumento: se le
// mandan notas y se recogen todas las salidas. No abre la ventana del plugin ni ningún panel.
// Identidad, buses, parámetros, latencia, estado guardado por el antiguo y abierto en el nuevo, y sonido.
// uso: compara_vst3 ANTIGUO.vst3 NUEVO.vst3 DATOS [parte: ficha|proyectos|offline|vivo|auto] [primero] [proyectos]
// DATOS: carpeta con las tomas sintéticas (tomaA, tomaB, tomaC) y proyectos.tsv (harness/examples/compara_tomas.rs).
#include "public.sdk/source/vst/hosting/eventlist.h"
#include "public.sdk/source/vst/hosting/hostclasses.h"
#include "public.sdk/source/vst/hosting/module.h"
#include "public.sdk/source/vst/hosting/parameterchanges.h"
#include "public.sdk/source/common/memorystream.h"
#include "public.sdk/source/vst/utility/stringconvert.h"
#include "pluginterfaces/vst/ivstaudioprocessor.h"
#include "pluginterfaces/vst/ivstcomponent.h"
#include "pluginterfaces/vst/ivsteditcontroller.h"
#include "pluginterfaces/vst/ivstmidicontrollers.h"
#include "pluginterfaces/vst/ivstprocesscontext.h"
#include "pluginterfaces/vst/ivstunits.h"
#include <CoreFoundation/CoreFoundation.h>
#include <array>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <map>
#include <random>
#include <unistd.h>
using namespace Steinberg;
using namespace Steinberg::Vst;
namespace Steinberg { FUnknown* gStandardPluginContext = nullptr; }
static int fails = 0;
static void check(bool ok, const std::string& what) { printf("%s %s\n", ok ? "  ok   " : "  FALLO", what.c_str()); fails += !ok; }
using Values = std::map<ParamID, double>;
using Fields = std::map<std::string, std::string>;
static std::string text(const TChar* s) { return StringConvert::convert(s); }
static void pump(double s) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, s, false); }
static void settle() { for (int i = 0; i < 100; i++) pump(0.015); } // 1,5 s para el hilo que construye el kit

struct Plug {
  VST3::Hosting::Module::Ptr mod; VST3::Hosting::ClassInfo info;
  IPtr<IComponent> comp; IPtr<IAudioProcessor> proc; IPtr<IEditController> ctl;
  static constexpr int N = 512; bool active = false; int32 mode = kRealtime; double sr = 48000; int64 pos = 0;
  bool load(const char* path) {
    std::string err; mod = VST3::Hosting::Module::create(path, err);
    if (!mod) { printf("no carga %s: %s\n", path, err.c_str()); return false; }
    for (auto& c : mod->getFactory().classInfos()) if (c.category() == kVstAudioEffectClass) info = c;
    return create();
  }
  bool create() {
    comp = mod->getFactory().createInstance<IComponent>(info.ID());
    if (!comp || comp->initialize(gStandardPluginContext) != kResultOk) return false;
    proc = FUnknownPtr<IAudioProcessor>(comp); ctl = FUnknownPtr<IEditController>(comp);
    return proc && ctl;
  }
  void start(int32 m = kRealtime, double rate = 48000) {
    mode = m; sr = rate; pos = 0;
    SpeakerArrangement s = SpeakerArr::kStereo; proc->setBusArrangements(nullptr, 0, &s, 1);
    ProcessSetup ps{mode, kSample32, N, sr}; proc->setupProcessing(ps);
    for (int d : {kInput, kOutput}) for (int t : {kAudio, kEvent}) for (int i = 0; i < comp->getBusCount(t, d); i++) comp->activateBus(t, d, i, true);
    comp->setActive(true); proc->setProcessing(true); active = true;
  }
  void stop() { if (active) { proc->setProcessing(false); comp->setActive(false); active = false; } }
  void end() { if (!comp) return; stop(); ctl = nullptr; proc = nullptr; comp->terminate(); comp = nullptr; }
  Values values() { Values v; for (int i = 0; i < ctl->getParameterCount(); i++) { ParameterInfo p{}; ctl->getParameterInfo(i, p); v[p.id] = ctl->getParamNormalized(p.id); } return v; }
  // procesa `blocks` bloques con todas las salidas seguidas. Con `notes`, una nota cada dos bloques (30-80, en muestras
  // sueltas); `at` = cambios de parámetro por bloque
  std::vector<float> run(int blocks, bool notes, const std::map<int, Values>& at = {}) {
    std::vector<float> out; int buses = comp->getBusCount(kAudio, kOutput);
    std::vector<int> ch(buses); for (int i = 0; i < buses; i++) { BusInfo b{}; comp->getBusInfo(kAudio, kOutput, i, b); ch[i] = b.channelCount; }
    std::vector<std::vector<std::vector<float>>> data(buses); std::vector<std::vector<float*>> ptr(buses); std::vector<AudioBusBuffers> ob(buses);
    for (int i = 0; i < buses; i++) { data[i].assign(ch[i], std::vector<float>(N)); for (auto& c : data[i]) ptr[i].push_back(c.data()); ob[i].numChannels = ch[i]; ob[i].channelBuffers32 = ptr[i].data(); }
    for (int b = 0; b < blocks; b++, pos += N) {
      for (auto& bus : data) for (auto& c : bus) std::fill(c.begin(), c.end(), 0.5f); // lo que no escriba, se nota
      EventList ev, evo;
      if (notes && b % 2 == 0) { int k = b / 2; Event e{}; e.sampleOffset = (k * 137) % N; e.type = Event::kNoteOnEvent; e.noteOn.pitch = (int16)(30 + (k * 7) % 51); e.noteOn.velocity = (float)(1 + (k * 53) % 127) / 127.f; e.noteOn.noteId = -1; ev.addEvent(e); }
      ParameterChanges pc, po; if (auto f = at.find(b); f != at.end()) for (auto& [id, v] : f->second) { ctl->setParamNormalized(id, v); int32 k; auto* q = pc.addParameterData(id, k); q->addPoint(0, v, k); }
      ProcessContext ctx{}; ctx.sampleRate = sr; ctx.tempo = 120; ctx.state = ProcessContext::kPlaying | ProcessContext::kTempoValid; ctx.projectTimeSamples = pos;
      ProcessData pd{}; pd.processMode = mode; pd.symbolicSampleSize = kSample32; pd.numSamples = N; pd.numOutputs = buses; pd.outputs = ob.data(); pd.inputEvents = &ev; pd.outputEvents = &evo; pd.inputParameterChanges = &pc; pd.outputParameterChanges = &po; pd.processContext = &ctx;
      if (proc->process(pd) != kResultOk) printf("  process falla\n");
      for (auto& bus : data) for (auto& c : bus) out.insert(out.end(), c.begin(), c.end());
      pump(0.0);
    }
    return out;
  }
  std::vector<char> save() { MemoryStream m; comp->getState(&m); return {m.getData(), m.getData() + m.getSize()}; }
  bool open(const std::vector<char>& s) { MemoryStream m((void*)s.data(), (TSize)s.size()); bool ok = comp->setState(&m) == kResultOk; m.seek(0, IBStream::kIBSeekSet, nullptr); ctl->setComponentState(&m); return ok; }
};

static double maxdiff(const Values& a, const Values& b) { double d = 0; for (auto& [k, v] : a) d = std::max(d, b.count(k) ? std::fabs(v - b.at(k)) : 1e9); return d; }
// pico y residuo en dB
static double db(double p) { return p > 0 ? 20 * std::log10(p) : -999; }
static double peak(const std::vector<float>& a) { double p = 0; for (float x : a) p = std::max(p, (double)std::fabs(x)); return db(p); }
static double resid(const std::vector<float>& a, const std::vector<float>& b) { if (a.size() != b.size()) return 999; double p = 0; for (size_t i = 0; i < a.size(); i++) p = std::max(p, (double)std::fabs(a[i] - b[i])); return db(p); }

// las cadenas de «fields» del JSON del estado, tal cual (con sus escapes)
static Fields fields(const std::vector<char>& s) {
  Fields f; std::string j(s.begin(), s.end()); size_t i = j.find("\"fields\":{"); if (i == std::string::npos) return f; i += 10;
  auto str = [&] { std::string o; for (i++; i < j.size() && j[i] != '"'; i++) { if (j[i] == '\\') o += j[i++]; o += j[i]; } i++; return o; };
  while (i < j.size() && j[i] == '"') { auto k = str(); i++; f[k] = str(); if (j[i] == ',') i++; }
  return f;
}
static std::string escape(const std::string& s) { std::string o; for (char c : s) { if (c == '"' || c == '\\') o += '\\'; o += c; } return o; }
struct Project { std::string take, pads, view, theme, zoom; };
static std::vector<Project> read_projects(const std::string& dir) {
  std::vector<Project> v; std::ifstream in(dir + "/proyectos.tsv"); std::string l;
  while (std::getline(in, l)) { Project p; std::string* f[] = {&p.take, &p.pads, &p.view, &p.theme, &p.zoom}; size_t a = 0; for (auto* x : f) { size_t b = l.find('\t', a); *x = l.substr(a, b - a); a = b + 1; } v.push_back(p); }
  return v;
}
// el estado de fábrica del antiguo con la toma y los demás campos de `p`
static std::vector<char> inject(const std::vector<char>& base, const Project& p) {
  Fields f = fields(base); std::string j(base.begin(), base.end());
  f["take"] = escape(p.take); f["pads"] = escape(p.pads); f["view"] = p.view; f["ui-theme"] = p.theme; f["zoom"] = p.zoom;
  std::string all; for (auto& [k, v] : f) all += (all.empty() ? "\"" : ",\"") + k + "\":\"" + v + "\"";
  size_t i = j.find("\"fields\":{") + 10, e = i; bool q = false;
  for (; e < j.size(); e++) { if (j[e] == '\\') e++; else if (j[e] == '"') q = !q; else if (j[e] == '}' && !q) break; }
  j.replace(i, e - i, all); return {j.begin(), j.end()};
}

static std::string buses(Plug& p) {
  std::string o; char l[256];
  for (int t : {kAudio, kEvent}) for (int d : {kInput, kOutput}) { snprintf(l, sizeof l, "   %s %s: %d\n", t == kAudio ? "audio" : "eventos", d == kInput ? "entrada" : "salida", p.comp->getBusCount(t, d)); o += l;
    for (int i = 0; i < p.comp->getBusCount(t, d); i++) { BusInfo b{}; p.comp->getBusInfo(t, d, i, b); snprintf(l, sizeof l, "      «%s» canales %d tipo %d flags %x\n", text(b.name).c_str(), b.channelCount, b.busType, b.flags); o += l; } }
  return o;
}

int main(int c, char** v) {
  if (c < 4) return 2;
  alarm(150); // límite de tiempo: si el cargador se queda colgado, se corta
  gStandardPluginContext = new HostApplication();
  std::string dir = v[3], part = c > 4 ? v[4] : "ficha"; int first = c > 5 ? atoi(v[5]) : 0, count = c > 6 ? atoi(v[6]) : 8;
  Plug o, n; if (!o.load(v[1]) || !n.load(v[2])) return 1;
  std::vector<ParameterInfo> po, pn; auto read = [](Plug& p, auto& m) { for (int i = 0; i < p.ctl->getParameterCount(); i++) { ParameterInfo x{}; p.ctl->getParameterInfo(i, x); m.push_back(x); } }; read(o, po); read(n, pn);
  auto base = o.save(); auto projects = read_projects(dir); auto defaults = o.values();
  if (projects.size() < 40) { printf("faltan los proyectos en %s\n", dir.c_str()); return 1; }
  // los mandos del antiguo (que el nuevo no añada ninguno lo mira «ficha»)
  auto old_values = [&](Plug& p) { Values r; for (auto& x : po) r[x.id] = p.ctl->getParamNormalized(x.id); return r; };
  std::mt19937 rng(1000 + first); std::uniform_real_distribution<double> d(0, 1);
  auto random_values = [&] { Values s; for (auto& p : po) if (!(p.flags & (ParameterInfo::kIsBypass | ParameterInfo::kIsReadOnly))) { double x = d(rng); s[p.id] = p.stepCount > 0 ? std::round(x * p.stepCount) / p.stepCount : x; } return s; };
  // un proyecto guardado de verdad por el antiguo: abre la toma, se le mueven los mandos y guarda
  auto old_project = [&](const Project& p) { o.end(); o.create(); o.open(inject(base, p)); o.start(kOffline); o.run(4, false, {{0, random_values()}}); auto s = o.save(); o.end(); o.create(); return s; };
  auto fresh = [&] { o.end(); n.end(); o.create(); n.create(); };

  if (part == "ficha") {
    printf("identidad\n");
    printf("   antiguo %s «%s» %s %s\n   nuevo   %s «%s» %s %s\n", o.info.ID().toString().c_str(), o.info.name().c_str(), o.info.subCategoriesString().c_str(), o.info.vendor().c_str(), n.info.ID().toString().c_str(), n.info.name().c_str(), n.info.subCategoriesString().c_str(), n.info.vendor().c_str());
    check(o.info.ID() == n.info.ID(), "misma clase VST3"); check(o.info.name() == n.info.name(), "mismo nombre");
    // la marca visible cambió el 2026-12-25; los proyectos buscan el plugin por la clase, no por el fabricante
    check(o.info.vendor() == n.info.vendor() || (o.info.vendor() == "rezpanda" && n.info.vendor() == "La Noche Audio"), "mismo fabricante, o de rezpanda a La Noche Audio");
    check(o.info.subCategoriesString() == n.info.subCategoriesString(), "mismas subcategorías");
    printf("   versión: %s / %s\n", o.info.version().c_str(), n.info.version().c_str());
    auto bo = buses(o), bn = buses(n); printf("buses\n%s", bo.c_str()); if (bo != bn) printf("  nuevo:\n%s", bn.c_str()); check(bo == bn, "mismos buses de audio y de eventos");
    // disposiciones que se le pueden pedir: sin entradas y la salida en mono, estéreo o cuatro canales
    { std::string r[2]; int k = 0; for (Plug* p : {&o, &n}) { for (SpeakerArrangement want : {SpeakerArr::kMono, SpeakerArr::kStereo, SpeakerArr::k40Music}) { SpeakerArrangement w = want, got = 0, none = 0; auto res = p->proc->setBusArrangements(&none, 0, &w, 1); p->proc->getBusArrangement(kOutput, 0, got); char l[96]; snprintf(l, sizeof l, "   pide %llx: %s, queda %llx\n", (unsigned long long)want, res == kResultTrue ? "sí" : "no", (unsigned long long)got); r[k] += l; } k++; }
      printf("disposiciones de salida\n%s", r[0].c_str()); if (r[0] != r[1]) printf("  nuevo:\n%s", r[1].c_str()); check(r[0] == r[1], "mismas disposiciones"); o.end(); n.end(); o.create(); n.create(); }
    printf("parámetros\n   antiguo %zu, nuevo %zu\n", po.size(), pn.size());
    int ids = 0, tit = 0, step = 0, def = 0, flag = 0, txt = 0;
    for (size_t i = 0; i < po.size(); i++) {
      auto& a = po[i]; auto name = text(a.title); if (i >= pn.size() || pn[i].id != a.id) { ids++; printf("   en la posición %zu falta %u %s\n", i, a.id, name.c_str()); continue; } auto& b = pn[i];
      printf("   %zu %u «%s» pasos %d defecto %f flags %x\n", i, a.id, name.c_str(), a.stepCount, a.defaultNormalizedValue, a.flags);
      if (text(b.title) != name || text(a.shortTitle) != text(b.shortTitle)) { tit++; printf("   título: %s/%s → %s/%s\n", name.c_str(), text(a.shortTitle).c_str(), text(b.title).c_str(), text(b.shortTitle).c_str()); }
      if (a.stepCount != b.stepCount) { step++; printf("   pasos de %s: %d → %d\n", name.c_str(), a.stepCount, b.stepCount); }
      if (std::fabs(a.defaultNormalizedValue - b.defaultNormalizedValue) > 1e-6) { def++; printf("   defecto de %s: %f → %f\n", name.c_str(), a.defaultNormalizedValue, b.defaultNormalizedValue); }
      if (a.flags != b.flags) { flag++; printf("   flags de %s: %x → %x\n", name.c_str(), a.flags, b.flags); }
      if (text(a.units) != text(b.units)) printf("   unidad de %s: «%s» → «%s»\n", name.c_str(), text(a.units).c_str(), text(b.units).c_str());
      for (int k = 0; k <= 100; k++) { double x = k / 100.0; String128 sa{}, sb{}; o.ctl->getParamStringByValue(a.id, x, sa); n.ctl->getParamStringByValue(a.id, x, sb); auto ta = text(sa), tb = text(sb), u = text(a.units); if (ta != tb && (u.empty() || (ta + u != tb && ta + " " + u != tb))) { if (!txt) printf("   texto de %s en %.2f: «%s» → «%s»\n", name.c_str(), x, ta.c_str(), tb.c_str()); txt++; } }
    }
    check(pn.size() == po.size(), "ningún parámetro que no estuviera en el antiguo"); check(!ids, "mismos ids y en el mismo orden"); check(!tit, "mismos nombres"); check(!step, "mismos pasos"); check(!def, "mismos valores por defecto"); check(!flag, "mismas opciones"); check(!txt, "mismo texto de los valores");
    if (pn.size() > po.size()) {
      std::map<int32, int> byflag; for (size_t i = po.size(); i < pn.size(); i++) byflag[pn[i].flags]++;
      printf("   AÑADIDOS: %zu, posiciones %zu-%zu, ids %u-%u\n", pn.size() - po.size(), po.size(), pn.size() - 1, pn[po.size()].id, pn.back().id);
      for (auto& [f, k] : byflag) printf("      flags %x (oculto %s, automatizable %s): %d\n", f, f & ParameterInfo::kIsHidden ? "sí" : "no", f & ParameterInfo::kCanAutomate ? "sí" : "no", k);
      for (size_t i : {po.size(), po.size() + 129, po.size() + 130, pn.size() - 1}) if (i < pn.size()) printf("      %zu: «%s» unidad %d\n", i, text(pn[i].title).c_str(), pn[i].unitId);
    }
    std::vector<std::array<int, 3>> extra;
    for (Plug* p : {&o, &n}) { FUnknownPtr<IUnitInfo> u(p->ctl); FUnknownPtr<IMidiMapping> m(p->ctl); ParamID id = 0; bool cc = false; for (int ch = 0; m && ch < 16; ch++) for (int k = 0; k < 131; k++) cc |= m->getMidiControllerAssignment(0, (int16)ch, (CtrlNumber)k, id) == kResultOk; // la raíz (id 0) no cuenta: VST3 la da por hecha, y clap-wrapper la declara siempre
      int units = 0; for (int i = 0; u && i < u->getUnitCount(); i++) { UnitInfo x{}; u->getUnitInfo(i, x); if (x.id != kRootUnitId) units++; else printf("   unidad raíz declarada: «%s»\n", text(x.name).c_str()); }
      for (auto& x : (p == &o ? po : pn)) units += x.unitId != kRootUnitId;
      extra.push_back({units, u ? u->getProgramListCount() : 0, cc}); printf("   %s: %d unidades, %d listas de programas, algún control MIDI asignado %s\n", p == &o ? "antiguo" : "nuevo", u ? u->getUnitCount() : 0, u ? u->getProgramListCount() : 0, cc ? "sí" : "no"); }
    check(extra[0] == extra[1], "ni unidades (salvo la raíz), ni listas de programas, ni controles MIDI de más");
    for (double sr : {44100.0, 48000.0, 96000.0}) {
      o.start(kRealtime, sr); n.start(kRealtime, sr); o.run(3, true); n.run(3, true);
      printf("   %.0f Hz: latencia %u/%u, cola %u/%u\n", sr, o.proc->getLatencySamples(), n.proc->getLatencySamples(), o.proc->getTailSamples(), n.proc->getTailSamples());
      check(o.proc->getLatencySamples() == n.proc->getLatencySamples() && o.proc->getTailSamples() == n.proc->getTailSamples(), "misma latencia y cola"); o.stop(); n.stop(); }
  }

  if (part == "proyectos") {
    printf("proyectos guardados con el antiguo (%d-%d; pares offline, impares en tiempo real)\n", first, first + count - 1);
    int badopen = 0, injected = 0, lat = 0, back = 0, persist = 0, silent = 0, downgrade = 0, other = 0; double worstv = 0, worsta = -999, again = -999, loud = 999, between = 999;
    std::vector<float> previous;
    for (int k = first; k < first + count; k++) {
      int32 mode = k % 2 ? kRealtime : kOffline; fresh();
      auto state = old_project(projects[k]); auto want = fields(state);
      injected += want["take"].find(k % 2 ? "tomaB" : "tomaA") != std::string::npos && want["pads"].size() > 40 && want["zoom"] == projects[k].zoom && want["view"] == projects[k].view && want["ui-theme"] == projects[k].theme;
      fresh(); if (!o.open(state) || !n.open(state)) badopen++;
      auto vo = old_values(o), vn = old_values(n); worstv = std::max(worstv, maxdiff(vo, vn)); other += maxdiff(vo, defaults) > 1e-3;
      o.start(mode); n.start(mode); if (mode == kRealtime) settle();
      auto a = o.run(300, true), b = n.run(300, true); worsta = std::max(worsta, resid(a, b)); loud = std::min(loud, peak(a)); silent += peak(b) < -60 || peak(a) < -60;
      if (!previous.empty()) between = std::min(between, resid(a, previous)); previous = a;
      lat += o.proc->getLatencySamples() != n.proc->getLatencySamples(); auto s2 = n.save();
      // el nuevo guarda y vuelve a abrir lo suyo
      n.end(); n.create(); if (!n.open(s2)) back++; persist += fields(s2) != want || fields(n.save()) != want; back += maxdiff(vo, old_values(n)) > 1e-6;
      n.start(mode); if (mode == kRealtime) settle(); again = std::max(again, resid(a, n.run(300, true)));
      o.end(); o.create(); downgrade += o.open(s2) && fields(o.save()) == want;
    }
    printf("   mayor diferencia: %.2g en los mandos, %.1f dBFS en el sonido; reabierto en el nuevo %.1f dBFS; pico más flojo %.1f dBFS; entre proyectos distintos, al menos %.1f dBFS\n", worstv, worsta, again, loud, between);
    printf("   el antiguo abre lo que guarda el nuevo: %d de %d\n", downgrade, count);
    check(injected == count, "lo guardado por el antiguo lleva la toma, los pads y la vista"); check(other == count, "los mandos no son los de fábrica"); check(!badopen, "el nuevo acepta el estado antiguo"); check(worstv < 1e-6, "mismos mandos"); check(worsta < -120, "mismo sonido"); check(!silent, "no es silencio (cada proyecto pasa de -60 dBFS)"); check(between > -40, "control: cada proyecto suena distinto"); check(!lat, "misma latencia"); check(!back && again < -120, "el nuevo guarda y vuelve a abrir, y suena igual"); check(!persist, "conserva las claves persist (take, pads, editor-state, zoom, ui-theme, view)");
  }

  if (part == "offline") {
    // toma grande, sin dar tiempo a nada: en offline `process` espera al kit; en tiempo real no
    printf("render offline nada más abrir (toma de 92 s)\n");
    Project p = projects[0]; p.take = "{\"folder\":\"" + dir + "/tomaC\"}"; p.pads = "{}";
    auto state = inject(base, p);
    auto first_blocks = [&](Plug& x, int32 mode) { x.end(); x.create(); x.open(state); x.start(mode); auto r = x.run(300, true); x.stop(); return r; };
    auto head = [](const std::vector<float>& r) { return std::vector<float>(r.begin(), r.begin() + 20 * 2 * Plug::N); };
    auto rt = head(first_blocks(n, kRealtime)); settle(); settle();
    auto a = first_blocks(o, kOffline), b = first_blocks(n, kOffline);
    printf("   primeros 20 bloques: antiguo offline %.1f, nuevo offline %.1f, control nuevo en tiempo real %.1f dBFS; residuo %.1f dBFS\n", peak(head(a)), peak(head(b)), peak(rt), resid(a, b));
    check(peak(head(a)) > -40 && peak(head(b)) > -40, "el render offline espera al kit"); check(peak(rt) < -100, "control: en tiempo real el kit aún no está"); check(resid(a, b) < -120, "mismo sonido");
  }

  if (part == "vivo") {
    // otro estado (otra toma) con el plugin ya activo y sonando: deshacer, cambiar de preset
    printf("cambio de toma con el plugin activo\n");
    for (int32 mode : {kOffline, kRealtime}) {
      fresh(); auto s1 = old_project(projects[first]), s2 = old_project(projects[first + 1]); fresh();
      o.open(s1); n.open(s1); o.start(mode); n.start(mode); if (mode == kRealtime) settle();
      auto a1 = o.run(100, true), b1 = n.run(100, true);
      o.open(s2); n.open(s2); if (mode == kRealtime) settle();
      auto a2 = o.run(300, true), b2 = n.run(300, true);
      auto same = fields(n.save()) == fields(s2);
      o.end(); n.end(); o.create(); o.open(s1); o.start(mode); if (mode == kRealtime) settle(); o.run(100, true); auto control = o.run(300, true);
      printf("   %s: antes %.1f dBFS, después %.1f dBFS (pico %.1f); control sin cambiar de toma %.1f dBFS\n", mode == kOffline ? "offline" : "tiempo real", resid(a1, b1), resid(a2, b2), peak(a2), resid(a2, control));
      check(resid(a1, b1) < -120 && resid(a2, b2) < -120, "mismo sonido"); check(same && peak(a2) > -40 && resid(a2, control) > -40, "la toma nueva ha entrado");
    }
  }

  if (part == "auto") {
    printf("automatización con notas (cambios cada 10 bloques, %d proyectos)\n", count);
    std::map<int, Values> at; std::map<ParamID, double> diff; for (int b = 10; b < 300; b += 10) at[b] = random_values();
    double worst = -999, loud = 999, vdiff = 0, sdiff = 0; int otro = 0;
    for (int k = first; k < first + count; k++) {
      fresh(); auto state = old_project(projects[k]); fresh(); o.open(state); n.open(state);
      int32 mode = k % 2 ? kRealtime : kOffline; o.start(mode); n.start(mode); if (mode == kRealtime) settle();
      auto a = o.run(300, true, at), b = n.run(300, true, at); worst = std::max(worst, resid(a, b)); loud = std::min(loud, peak(a)); vdiff = std::max(vdiff, maxdiff(old_values(o), old_values(n)));
      for (auto& p : po) { String128 sa{}, sb{}; o.ctl->getParamStringByValue(p.id, o.ctl->getParamNormalized(p.id), sa); o.ctl->getParamStringByValue(p.id, n.ctl->getParamNormalized(p.id), sb); otro += text(sa) != text(sb); double dif = std::fabs(o.ctl->getParamNormalized(p.id) - n.ctl->getParamNormalized(p.id)); if (dif > 1e-6 && dif > diff[p.id]) diff[p.id] = dif; }
      // lo que se guarda, abierto de nuevo
      { auto so = o.save(), sn = n.save(); o.end(); n.end(); o.create(); n.create(); o.open(so); n.open(sn); sdiff = std::max(sdiff, maxdiff(old_values(o), old_values(n))); }
    }
    // el valor normalizado puede diferir en los mandos con paso (el nuevo devuelve el que escribió el host, sin
    // redondear): se enseña, y se comprueban el texto, el sonido y lo que se guarda
    printf("   residuo %.1f dBFS, mandos %.2g, pico más flojo %.1f dBFS\n", worst, vdiff, loud); for (auto& p : po) if (diff[p.id] > 0) printf("   %s: hasta %.2g normalizado\n", text(p.title).c_str(), diff[p.id]);
    check(worst < -120, "mismo sonido"); check(loud > -60, "no es silencio"); check(!otro, "los mandos enseñan lo mismo al final");
    printf("   al reabrir lo guardado por cada uno: %.2g\n", sdiff); check(sdiff < 1e-6, "lo guardado tras automatizar vuelve con los mismos mandos");
  }
  printf("%s (%d fallos)\n", fails ? "HAY DIFERENCIAS" : "TODO IGUAL", fails); fflush(stdout); _Exit(fails ? 1 : 0);
}
