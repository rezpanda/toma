//! Lo que tarda va aquí, en hilos propios: construir el kit, crear el Drum Rack y elegir la carpeta. El audio y la ventana
//! solo miran el resultado.

use auto_sample_core::config::{KitConfig, PadConfigs, Tuning};
use auto_sample_core::engine::Macros;
use auto_sample_core::export;
use auto_sample_core::kit::{self, AtomicF32, Kit};
use auto_sample_core::session::{self, Session};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Job {
    running: bool,
    /// Lo último que se pidió.
    wanted: Option<KitConfig>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Export {
    #[default]
    Idle,
    Running,
    Done(PathBuf),
    Failed(String),
}

/// Lo que entra en el audio o sale de él. El audio solo hace `try_lock`: si está ocupado, lo deja para el bloque siguiente.
struct Handoff<T>(Mutex<Option<T>>);

impl<T> Default for Handoff<T> {
    /// En macOS el `Mutex` de Rust reserva memoria la primera vez que se bloquea: se estrena aquí para que no sea en el audio.
    fn default() -> Self {
        let m = Mutex::new(None);
        drop(lock(&m));
        Handoff(m)
    }
}

#[derive(Default)]
pub struct Loader {
    job: Mutex<Job>,
    /// El kit de ahora, para la ventana.
    kit: Mutex<Option<Arc<Kit>>>,
    /// El que el audio aún no ha cogido.
    to_audio: Handoff<Option<Arc<Kit>>>,
    /// El que el audio ha soltado: se libera fuera de él.
    spent: Handoff<Arc<Kit>>,
    loading: AtomicBool,
    /// Carpetas elegidas que aún se están mirando.
    opening: AtomicU32,
    /// Cuántas se han elegido: manda la última.
    opened: AtomicU32,
    stage: Mutex<&'static str>,
    progress: AtomicF32,
    error: Mutex<Option<String>>,
    export: Mutex<Export>,
    export_progress: AtomicF32,
    choosing: AtomicBool,
    /// Sube con cada kit (para lo que la ventana calcula una vez).
    revision: AtomicU32,
}

const STAGES: [&str; 4] = ["Leyendo las pistas", "Buscando golpes", "Cortando", "Listo"];

impl Loader {
    pub fn kit(&self) -> Option<Arc<Kit>> {
        lock(&self.kit).clone()
    }
    pub fn revision(&self) -> u32 {
        self.revision.load(Ordering::Acquire)
    }
    /// En qué anda y cuánto lleva, si está en algo.
    pub fn loading(&self) -> Option<(&'static str, f32)> {
        if self.opening.load(Ordering::Acquire) > 0 {
            return Some((STAGES[0], 0.0));
        }
        self.loading.load(Ordering::Acquire).then(|| (*lock(&self.stage), self.progress.get()))
    }
    pub fn error(&self) -> Option<String> {
        lock(&self.error).clone()
    }
    pub fn export(&self) -> (Export, f32) {
        (lock(&self.export).clone(), self.export_progress.get())
    }
    pub fn choosing(&self) -> bool {
        self.choosing.load(Ordering::Relaxed)
    }

    /// Construye el kit de `take` si no es el que hay. Vale llamarla en cada frame; lo último que se pide gana.
    pub fn ensure(self: &Arc<Self>, take: &KitConfig, pads: &Arc<RwLock<PadConfigs>>) {
        let mut job = lock(&self.job);
        if job.wanted.as_ref() == Some(take) || (job.wanted.is_none() && take.folder.is_empty()) {
            return;
        }
        job.wanted = Some(take.clone());
        if job.running {
            return;
        }
        job.running = true;
        self.progress.set(0.0);
        self.loading.store(true, Ordering::Release);
        let (me, pads) = (self.clone(), pads.clone());
        std::thread::spawn(move || me.work(&pads));
    }

    fn work(&self, pads: &RwLock<PadConfigs>) {
        loop {
            let Some(take) = lock(&self.job).wanted.clone() else { return };
            let result = if take.folder.is_empty() {
                Ok(None)
            } else {
                // un fallo inesperado en un archivo raro no puede dejar la ventana esperando para siempre
                std::panic::catch_unwind(|| {
                    kit::build(&take, &|stage, p| {
                        *lock(&self.stage) = STAGES.iter().find(|s| **s == stage).copied().unwrap_or(STAGES[0]);
                        self.progress.set(p);
                    })
                })
                .unwrap_or_else(|_| Err("algo ha fallado al leer esa toma".into()))
                .map(Some)
            };
            let mut job = lock(&self.job);
            if job.wanted.as_ref() != Some(&take) {
                continue; // mientras tanto se pidió otra cosa
            }
            match result {
                Ok(new) => {
                    let new = new.map(Arc::new);
                    if let Some(k) = &new {
                        k.apply(&pads.read().unwrap_or_else(|e| e.into_inner()));
                    }
                    *lock(&self.error) = None;
                    *lock(&self.kit) = new.clone();
                    *lock(&self.to_audio.0) = Some(new);
                }
                // el kit de antes se queda: se sigue pudiendo tocar mientras se arregla
                Err(e) => *lock(&self.error) = Some(e),
            }
            self.revision.fetch_add(1, Ordering::Release);
            job.running = false;
            self.loading.store(false, Ordering::Release);
            return;
        }
    }

    /// Pone en el kit de ahora los ajustes de los pads (el host ha cargado otro estado con la misma toma).
    pub fn apply(&self, pads: &RwLock<PadConfigs>) {
        if let Some(k) = self.kit() {
            k.apply(&pads.read().unwrap_or_else(|e| e.into_inner()));
        }
    }

    /// Enseña una carga a medias, para las capturas de la ventana.
    #[doc(hidden)]
    pub fn pretend_loading(&self, stage: usize, at: f32) {
        *lock(&self.stage) = STAGES[stage];
        self.progress.set(at);
        self.loading.store(true, Ordering::Release);
    }

    /// Espera a que no quede nada por construir (render offline, pruebas).
    pub fn wait(&self) {
        while self.opening.load(Ordering::Acquire) > 0 || self.loading.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    // --- Hilo de audio: nunca espera ni libera -----------------------------------------------------------------------

    /// El kit nuevo, si lo hay y nadie lo está tocando.
    pub fn take_for_audio(&self) -> Option<Option<Arc<Kit>>> {
        self.to_audio.0.try_lock().ok()?.take()
    }
    /// Deja un kit viejo para que lo libere otro hilo. Lo devuelve si el sitio está ocupado.
    pub fn give_back(&self, kit: Arc<Kit>) -> Option<Arc<Kit>> {
        match self.spent.0.try_lock() {
            Ok(mut s) if s.is_none() => {
                *s = Some(kit);
                None
            }
            _ => Some(kit),
        }
    }
    /// Vuelve a pasar el kit al audio (el host ha creado el motor de nuevo).
    pub fn resend(&self) {
        let kit = self.kit();
        *lock(&self.to_audio.0) = Some(kit);
    }
    pub fn clean(&self) {
        let old = lock(&self.spent.0).take();
        drop(old);
    }

    // --- Drum Rack y carpeta --------------------------------------------------------------------------------------------

    /// Crea el Drum Rack en la User Library (o en `out`, en las pruebas).
    pub fn export_rack(self: &Arc<Self>, m: Macros, out: Option<PathBuf>) {
        let Some(kit) = self.kit() else { return };
        let mut e = lock(&self.export);
        if *e == Export::Running {
            return;
        }
        *e = Export::Running;
        self.export_progress.set(0.0);
        let me = self.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| export::drum_rack(&kit, &m, out.as_deref(), &|p| me.export_progress.set(p)))
                .unwrap_or_else(|_| Err("algo ha fallado al crear el Drum Rack".into()));
            *lock(&me.export) = match r {
                Ok(path) => Export::Done(path),
                Err(e) => Export::Failed(e),
            };
        });
    }

    /// El cuadro del sistema para elegir la carpeta; la respuesta llega luego. Se abre desde la cola principal, con el frame
    /// ya terminado: al abrirse le quita el foco a la ventana del plugin, y si está dibujando, el aviso la pilla ocupada y
    /// el proceso entero (el DAW) aborta. `tools/clap_host.mm` lo comprueba.
    pub fn choose_folder(self: &Arc<Self>, take: &Arc<RwLock<KitConfig>>, pads: &Arc<RwLock<PadConfigs>>) {
        if self.choosing.swap(true, Ordering::Relaxed) {
            return;
        }
        let (me, take, pads) = (self.clone(), take.clone(), pads.clone());
        dispatch::Queue::main().exec_async(move || {
            crate::panel::choose_folder("Elige la carpeta con las pistas de la toma", move |folder| {
                if let Some(f) = folder {
                    me.open(&f, &take, &pads);
                }
                me.choosing.store(false, Ordering::Relaxed);
            });
        });
    }

    /// Cambia de toma. Si es la misma en otra carpeta, se conserva todo; si es otra, se olvidan los golpes quitados o metidos a
    /// mano y los pads, y los ajustes de detección se quedan. De un archivo vale su carpeta. Hay que leer el disco para
    /// saberlo, así que va en un hilo.
    pub fn open(self: &Arc<Self>, path: &Path, take: &Arc<RwLock<KitConfig>>, pads: &Arc<RwLock<PadConfigs>>) {
        self.opening.fetch_add(1, Ordering::AcqRel);
        let turn = self.opened.fetch_add(1, Ordering::AcqRel) + 1;
        let (me, path, take, pads) = (self.clone(), path.to_owned(), take.clone(), pads.clone());
        std::thread::spawn(move || {
            // si no se puede leer, `ensure` lo intentará y dirá por qué
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.look(&path, turn, &take, &pads)));
            me.opening.fetch_sub(1, Ordering::AcqRel);
        });
    }

    fn look(self: &Arc<Self>, path: &Path, turn: u32, take: &RwLock<KitConfig>, pads: &Arc<RwLock<PadConfigs>>) {
        let folder = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        let found = std::panic::catch_unwind(|| session::scan(folder)).ok().and_then(Result::ok);
        let folder = folder.display().to_string();
        let new = {
            let mut t = take.write().unwrap_or_else(|e| e.into_inner());
            if self.opened.load(Ordering::Acquire) != turn {
                return; // mientras tanto se ha elegido otra
            }
            if let Some(k) = self.kit().filter(|k| t.files.is_empty() && k.config.folder == t.folder) {
                t.files = k.files.clone(); // proyecto de antes de que se guardaran
            }
            // con una carpeta que no vale no se olvida nada: puede ser un despiste
            if let Some(s) = &found {
                let mut p = pads.write().unwrap_or_else(|e| e.into_inner());
                if t.folder != folder && !same_take(&t, &p, s) {
                    t.excluded.clear();
                    t.included.clear();
                    p.clear();
                    // un proyecto de antes, sin tocar: la toma nueva, con lo de fábrica de ahora
                    if t.tuning == Tuning::default() {
                        t.tuning = Tuning::factory();
                    }
                }
                t.files = s.files();
            }
            if t.folder == folder {
                // la misma carpeta otra vez: puede haber pistas nuevas
                lock(&self.job).wanted = None;
            }
            t.folder = folder;
            t.clone()
        };
        *lock(&self.export) = Export::Idle;
        self.ensure(&new, pads);
    }
}

/// Si lo que hay en la carpeta nueva es la toma de antes.
fn same_take(t: &KitConfig, pads: &PadConfigs, new: &Session) -> bool {
    if !t.files.is_empty() {
        return t.files == new.files();
    }
    // un proyecto que no guardó los archivos: si en su carpeta ya no hay una toma y todo lo guardado encaja, se ha
    // movido
    let pieces = new.pieces();
    !t.folder.is_empty()
        && session::scan(Path::new(&t.folder)).is_err()
        && t.excluded.keys().chain(t.included.keys()).chain(pads.keys()).all(|p| pieces.contains(p))
        && pads.iter().all(|(p, c)| {
            let mics = new.mics_for(p);
            c.mics.keys().all(|m| mics.iter().any(|&i| new.tracks[i].mic == *m))
        })
}

/// Enseña un archivo en el Finder.
pub fn reveal(path: &Path) {
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
}
