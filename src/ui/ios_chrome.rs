use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, ffi::c_void};

type Handler = Box<dyn FnMut(i32)>;
thread_local! { static HANDLER: RefCell<Option<Handler>> = RefCell::new(None); }

unsafe extern "C" {
    fn ht_reader_update_chrome(view: *mut c_void, nested: bool, menu_open: bool, dark: bool);
}

#[unsafe(no_mangle)]
extern "C" fn ht_reader_chrome_action(action: i32) {
    HANDLER.with(|handler| {
        if let Some(handler) = handler.borrow_mut().as_mut() {
            handler(action);
        }
    });
}

pub(super) fn install(window: &mut Window, cx: &mut Context<Reader>) {
    let reader = cx.entity().downgrade();
    let mut window = window.to_async(cx);
    HANDLER.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move |action| {
            let _ = reader.update_in(&mut window, |reader, _, cx| match action {
                0 => reader.back(cx),
                1 if reader.stack.len() == 1 => {
                    reader.menu_open = !reader.menu_open;
                    if reader.menu_open {
                        reader.top().scroll.set_offset(point(px(0.), px(0.)));
                    }
                    cx.notify();
                }
                _ => {}
            });
        }))
    });
}

pub(super) fn update(window: &Window, nested: bool, menu_open: bool, dark: bool) -> bool {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else {
        return false;
    };
    // UIKit owns the borrowed view for the lifetime of the window handle. GPUI renders on the main thread.
    unsafe { ht_reader_update_chrome(handle.ui_view.as_ptr(), nested, menu_open, dark) };
    true
}
