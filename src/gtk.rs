#![allow(clippy::duplicated_attributes)]
// GTK 3 / GLib C ABI. All widget access stays on the GTK main thread.
// GTK owns the widgets; the menu, indicator and window live until process exit.
#![allow(non_camel_case_types)]
use std::ffi::{CStr, CString, c_char, c_void};
pub type P = *mut c_void;
pub type S = *const c_char;
pub const NIL: P = std::ptr::null_mut();
pub fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "�")).unwrap()
}
pub unsafe fn string(s: S) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
}
#[repr(C)]
pub struct List {
    pub data: P,
    pub next: *mut List,
}
#[link(name = "libgdk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libgtk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libgobject-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libgio-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn gtk_init(a: P, b: P);
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_window_new(t: i32) -> P;
    pub fn gtk_window_set_title(w: P, s: S);
    pub fn gtk_window_set_default_size(w: P, x: i32, y: i32);
    pub fn gtk_window_present(w: P);
    pub fn gtk_widget_hide(w: P);
    pub fn gtk_widget_show_all(w: P);
    pub fn gtk_widget_set_visible(w: P, visible: i32);
    pub fn gtk_widget_set_no_show_all(w: P, no_show: i32);
    pub fn gtk_progress_bar_new() -> P;
    pub fn gtk_progress_bar_set_fraction(w: P, value: f64);
    pub fn gtk_widget_destroy(w: P);
    pub fn gtk_container_add(w: P, c: P);
    pub fn gtk_container_set_border_width(w: P, n: u32);
    pub fn gtk_box_new(o: i32, n: i32) -> P;
    pub fn gtk_button_new_with_label(s: S) -> P;
    pub fn gtk_button_set_label(w: P, s: S);
    pub fn gtk_label_new(s: S) -> P;
    pub fn gtk_label_set_text(w: P, s: S);
    pub fn gtk_label_set_line_wrap(w: P, b: i32);
    pub fn gtk_label_set_max_width_chars(w: P, n: i32);
    pub fn gtk_menu_attach_to_widget(menu: P, widget: P, detach: P);
    pub fn gtk_menu_new() -> P;
    pub fn gtk_menu_item_new_with_label(s: S) -> P;
    pub fn gtk_menu_item_set_label(w: P, s: S);
    pub fn gtk_menu_shell_append(w: P, c: P);
    pub fn gtk_drag_dest_set(w: P, flags: i32, t: P, n: i32, a: i32);
    pub fn gtk_drag_dest_add_uri_targets(w: P);
    pub fn gtk_selection_data_get_uris(d: P) -> *mut S;
    pub fn g_filename_from_uri(s: S, h: P, e: P) -> S;
    pub fn g_strfreev(p: *mut S);
    pub fn g_get_user_special_dir(dir: i32) -> S;
    pub fn g_get_host_name() -> S;
    pub fn g_filename_to_uri(path: S, host: S, error: P) -> S;
    pub fn g_app_info_launch_default_for_uri_async(uri: S, context: P, cancel: P, cb: P, data: P);
    pub fn g_free(p: P);
    pub fn g_slist_free(p: *mut List);
    pub fn gtk_file_chooser_dialog_new(title: S, parent: P, action: i32, first: S, ...) -> P;
    pub fn gtk_file_chooser_set_select_multiple(w: P, b: i32);
    pub fn gtk_file_chooser_get_filenames(w: P) -> *mut List;
    pub fn gtk_message_dialog_new(parent: P, flags: i32, t: i32, buttons: i32, fmt: S, ...) -> P;
    pub fn gtk_dialog_set_default_response(w: P, id: i32);
    pub fn g_signal_connect_data(w: P, name: S, f: P, data: P, d: P, flags: u32) -> u64;
    pub fn g_timeout_add(ms: u32, f: extern "C" fn(P) -> i32, data: P) -> u32;
    pub fn g_unix_signal_add(sig: i32, f: extern "C" fn(P) -> i32, data: P) -> u32;
    pub fn g_bus_get_sync(t: i32, c: P, e: P) -> P;
    pub fn g_bus_own_name_on_connection(c: P, n: S, f: u32, a: P, l: P, d: P, x: P) -> u32;
    pub fn g_dbus_node_info_new_for_xml(s: S, e: P) -> P;
    pub fn g_dbus_node_info_lookup_interface(n: P, s: S) -> P;
    pub fn g_dbus_connection_register_object(
        c: P,
        path: S,
        info: P,
        v: *const [usize; 11],
        d: P,
        x: P,
        e: P,
    ) -> u32;
    pub fn g_dbus_method_invocation_return_value(i: P, v: P);
    pub fn g_variant_new_string(s: S) -> P;
    pub fn g_variant_get_child_value(v: P, i: usize) -> P;
    pub fn g_variant_n_children(v: P) -> usize;
    pub fn g_variant_get_string(v: P, n: P) -> S;
    pub fn g_variant_unref(v: P);
    pub fn g_variant_new_parsed(s: S, ...) -> P;
    pub fn g_dbus_connection_emit_signal(c: P, d: S, path: S, i: S, n: S, v: P, e: P) -> i32;
}
