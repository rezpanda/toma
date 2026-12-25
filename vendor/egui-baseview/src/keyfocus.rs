//! Teclado para los campos de texto en macOS (añadido para Vivaz/Bajíos).
//!
//! Algunos hosts (Ableton Live) abren el editor en un panel flotante que no se vuelve ventana
//! clave al hacer clic: la vista de baseview nunca recibe `keyDown` y lo que se escribe va al DAW.
//! Mientras egui quiere el teclado (un campo de texto con el foco) se hace clave la ventana del
//! plugin y primera respondedora la vista; al acabar se devuelve la ventana clave que había, para
//! que los atajos del DAW (espacio = play/stop) vuelvan a funcionar.

#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)] // las macros de `objc` miran `cargo-clippy`
mod imp {
    use objc::runtime::{Object, BOOL, NO};
    use objc::{class, msg_send, sel, sel_impl};
    use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};

    type Id = *mut Object;

    #[derive(Default)]
    pub struct KeyFocus {
        grabbed: bool,
        /// Ventana clave de antes (retenida), para devolverle el teclado.
        prev: usize,
    }

    fn view_of(window: &baseview::Window) -> Id {
        match window.raw_window_handle() {
            RawWindowHandle::AppKit(h) => h.ns_view as Id,
            _ => std::ptr::null_mut(),
        }
    }

    impl KeyFocus {
        pub fn update(&mut self, window: &baseview::Window, wants_keyboard: bool) {
            if wants_keyboard == self.grabbed {
                return;
            }
            self.grabbed = wants_keyboard;
            let view = view_of(window);
            if view.is_null() {
                return;
            }
            unsafe {
                let win: Id = msg_send![view, window];
                if win.is_null() {
                    return;
                }
                if wants_keyboard {
                    let app: Id = msg_send![class!(NSApplication), sharedApplication];
                    let prev: Id = msg_send![app, keyWindow];
                    self.release_prev();
                    if !prev.is_null() && prev != win {
                        let _: Id = msg_send![prev, retain];
                        self.prev = prev as usize;
                    }
                    let _: () = msg_send![win, makeKeyWindow];
                    let _: BOOL = msg_send![win, makeFirstResponder: view];
                } else {
                    let prev = self.prev as Id;
                    let is_key: BOOL = msg_send![win, isKeyWindow];
                    if !prev.is_null() && is_key != NO {
                        let visible: BOOL = msg_send![prev, isVisible];
                        if visible != NO {
                            let _: () = msg_send![prev, makeKeyWindow];
                        }
                    }
                    self.release_prev();
                }
            }
        }

        fn release_prev(&mut self) {
            if self.prev != 0 {
                unsafe {
                    let _: () = msg_send![self.prev as Id, release];
                }
                self.prev = 0;
            }
        }
    }

    impl Drop for KeyFocus {
        fn drop(&mut self) {
            self.release_prev();
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    #[derive(Default)]
    pub struct KeyFocus;

    impl KeyFocus {
        pub fn update(&mut self, _window: &baseview::Window, _wants_keyboard: bool) {}
    }
}

pub use imp::KeyFocus;
