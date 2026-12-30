//! Native StatusNotifierItem. The shell loads the SVG at its own scale.
use super::{Event, gtk::*, post};
use std::{cell::RefCell, ffi::CStr};
const PATH: &CStr = c"/StatusNotifierItem";
const IFACE: &CStr = c"org.kde.StatusNotifierItem";
thread_local! {static ICON:RefCell<String>=const{RefCell::new(String::new())};}
#[link(
    name = "libdbusmenu-gtk3.so.4",
    kind = "dylib",
    modifiers = "+verbatim"
)]
unsafe extern "C" {
    fn dbusmenu_gtk_parse_menu_structure(menu: P) -> P;
}
#[link(
    name = "libdbusmenu-glib.so.4",
    kind = "dylib",
    modifiers = "+verbatim"
)]
unsafe extern "C" {
    fn dbusmenu_server_new(path: S) -> P;
    fn dbusmenu_server_set_root(server: P, root: P);
}
unsafe extern "C" {
    fn g_bus_watch_name_on_connection(
        bus: P,
        name: S,
        flags: u32,
        appeared: P,
        vanished: P,
        data: P,
        free: P,
    ) -> u32;
    fn g_dbus_connection_call(
        bus: P,
        dest: S,
        path: S,
        iface: S,
        method: S,
        args: P,
        reply: P,
        flags: u32,
        timeout: i32,
        cancel: P,
        callback: P,
        data: P,
    );
    fn g_variant_new_object_path(path: S) -> P;
    fn g_variant_new_boolean(b: i32) -> P;
}
extern "C" fn appeared(bus: P, _: S, owner: S, _: P) {
    unsafe {
        g_dbus_connection_call(
            bus,
            owner,
            c"/StatusNotifierWatcher".as_ptr(),
            c"org.kde.StatusNotifierWatcher".as_ptr(),
            c"RegisterStatusNotifierItem".as_ptr(),
            g_variant_new_parsed(c"('/StatusNotifierItem',)".as_ptr()),
            NIL,
            0,
            -1,
            NIL,
            NIL,
            NIL,
        )
    }
}
fn action(name: &str) -> usize {
    match name {
        "Activate" => 2,
        "SecondaryActivate" | "XAyatanaSecondaryActivate" => 1,
        _ => 0,
    }
}
extern "C" fn method(_: P, _: S, _: S, _: S, name: S, _: P, i: P, _: P) {
    unsafe {
        post(Event::Action(action(&string(name))));
        g_dbus_method_invocation_return_value(i, NIL)
    }
}
extern "C" fn property(_: P, _: S, _: S, _: S, name: S, _: P, _: P) -> P {
    unsafe {
        let value = match string(name).as_str() {
            "Menu" => return g_variant_new_object_path(c"/Menu".as_ptr()),
            "ItemIsMenu" => return g_variant_new_boolean(0),
            "IconName" => return ICON.with(|s| g_variant_new_string(cs(&s.borrow()).as_ptr())),
            "Id" => c"linux-airdrop",
            "Category" => c"ApplicationStatus",
            "Status" => c"Active",
            _ => c"AirDrop",
        };
        g_variant_new_string(value.as_ptr())
    }
}
pub struct Tray(P);
impl Tray {
    pub fn new(menu: P) -> Self {
        unsafe {
            let bus = g_bus_get_sync(2, NIL, NIL);
            let server = dbusmenu_server_new(c"/Menu".as_ptr());
            dbusmenu_server_set_root(server, dbusmenu_gtk_parse_menu_structure(menu));
            let node=g_dbus_node_info_new_for_xml(c"<node><interface name='org.kde.StatusNotifierItem'>
 <property name='Category' type='s' access='read'/>
 <property name='Id' type='s' access='read'/>
 <property name='Title' type='s' access='read'/>
 <property name='Status' type='s' access='read'/>
 <property name='Menu' type='o' access='read'/>
 <property name='ItemIsMenu' type='b' access='read'/>
 <property name='IconName' type='s' access='read'/>
 <method name='Activate'><arg type='i' direction='in'/><arg type='i' direction='in'/></method>
 <method name='SecondaryActivate'><arg type='i' direction='in'/><arg type='i' direction='in'/></method>
 <method name='XAyatanaSecondaryActivate'><arg type='u' direction='in'/></method>
 <signal name='NewIcon'/>
 </interface></node>".as_ptr(),NIL);
            let mut vt = [0usize; 11];
            vt[0] = method as P as usize;
            vt[1] = property as P as usize;
            assert_ne!(
                g_dbus_connection_register_object(
                    bus,
                    PATH.as_ptr(),
                    g_dbus_node_info_lookup_interface(node, IFACE.as_ptr()),
                    &vt,
                    NIL,
                    NIL,
                    NIL
                ),
                0
            );
            g_bus_watch_name_on_connection(
                bus,
                c"org.kde.StatusNotifierWatcher".as_ptr(),
                0,
                appeared as P,
                NIL,
                NIL,
                NIL,
            );
            Self(bus)
        }
    }
    pub fn update(&mut self, path: String) {
        if ICON.replace(path.clone()) == path {
            return;
        }
        unsafe {
            g_dbus_connection_emit_signal(
                self.0,
                std::ptr::null(),
                PATH.as_ptr(),
                IFACE.as_ptr(),
                c"NewIcon".as_ptr(),
                NIL,
                NIL,
            );
        }
    }
}
#[test]
fn shell_actions() {
    assert_eq!(action("Activate"), 2);
    assert_eq!(action("SecondaryActivate"), 1);
    assert_eq!(action("XAyatanaSecondaryActivate"), 1);
}
