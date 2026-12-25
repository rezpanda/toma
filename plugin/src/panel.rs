//! El panel del sistema para elegir una carpeta.
//!
//! Va suelto y un nivel por encima de la ventana más alta. `rfd` lo colgaba de la ventana principal del DAW, y Live tiene las
//! de los plugins flotando encima: el panel salía por detrás.

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSFloatingWindowLevel, NSModalPanelWindowLevel, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSPopUpMenuWindowLevel};
use objc2_foundation::NSString;
use std::cell::Cell;
use std::path::PathBuf;

/// Lo abre y vuelve enseguida; `done` recibe la carpeta, o nada si se cancela. Solo en el hilo principal y fuera de un frame.
pub fn choose_folder(message: &str, done: impl FnOnce(Option<PathBuf>) + 'static) {
    let Some(mtm) = MainThreadMarker::new() else { return done(None) };
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setMessage(Some(&NSString::from_str(message)));
    // los menús y lo de más arriba no cuentan: el panel no puede taparlos
    let top = NSApplication::sharedApplication(mtm).windows().iter().filter(|w| w.isVisible()).map(|w| w.level()).filter(|&l| l < NSPopUpMenuWindowLevel - 1).max();
    panel.setLevel((top.unwrap_or(NSFloatingWindowLevel) + 1).max(NSModalPanelWindowLevel));
    let done = Cell::new(Some(done));
    let shown: Retained<NSOpenPanel> = panel.clone();
    let answer = RcBlock::new(move |r: NSModalResponse| {
        let picked = (r == NSModalResponseOK).then(|| shown.URL()).flatten().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()));
        if let Some(f) = done.take() {
            f(picked);
        }
    });
    panel.beginWithCompletionHandler(&answer);
    panel.makeKeyAndOrderFront(None);
}
