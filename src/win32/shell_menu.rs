//! Authentic Windows 11 Explorer Shell Context Menu (`IContextMenu` + `IContextMenu2` + `IContextMenu3`).
//! Right-clicking any real desktop icon inside the Icon Drawer opens the exact same context menu
//! as right-clicking it on the real Windows 11 Desktop (Open, Run as admin, Copy, Cut, Delete,
//! Rename, Properties, Open with, VS Code, 7-Zip, WinRAR, etc.) plus a compact "Ngăn kéo Icon" submenu.

use std::ffi::c_void;
use std::ptr;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, SetForegroundWindow, TrackPopupMenu, MF_POPUP,
    MF_SEPARATOR, MF_STRING, SW_SHOWNORMAL, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN,
};

use crate::win32::to_wide;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// IID_IShellFolder = {000214E6-0000-0000-C000-000000000046}
const IID_ISHELL_FOLDER: Guid = Guid {
    data1: 0x000214E6,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
// IID_IContextMenu = {000214E4-0000-0000-C000-000000000046}
const IID_ICONTEXT_MENU: Guid = Guid {
    data1: 0x000214E4,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
// IID_IContextMenu2 = {000214F4-0000-0000-C000-000000000046}
const IID_ICONTEXT_MENU2: Guid = Guid {
    data1: 0x000214F4,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
// IID_IContextMenu3 = {BCFCE0A0-EC17-11D0-8D10-00A0C90F2719}
const IID_ICONTEXT_MENU3: Guid = Guid {
    data1: 0xBCFCE0A0,
    data2: 0xEC17,
    data3: 0x11D0,
    data4: [0x8D, 0x10, 0x00, 0xA0, 0xC9, 0x0F, 0x27, 0x19],
};

const CMF_NORMAL: u32 = 0x0000_0000;
const CMF_EXPLORE: u32 = 0x0000_0004;
const SHELL_CMD_FIRST: u32 = 1;
const SHELL_CMD_LAST: u32 = 0x77FF;

#[repr(C)]
struct CmInvokeCommandInfo {
    cb_size: u32,
    f_mask: u32,
    hwnd: HWND,
    lp_verb: *const u8,
    lp_parameters: *const u8,
    lp_directory: *const u8,
    n_show: i32,
    dw_hot_key: u32,
    h_icon: *mut c_void,
}

#[derive(Clone, Copy)]
pub enum ShellMenuResult {
    None,
    ShellCommandInvoked,
    DrawerCommand(u32),
}

// Active IContextMenu2/3 pointers while TrackPopupMenu is open on the Drawer thread
static mut ACTIVE_CM2: *mut c_void = ptr::null_mut();
static mut ACTIVE_CM3: *mut c_void = ptr::null_mut();

#[inline]
unsafe fn vtbl_fn(obj: *mut c_void, idx: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(idx)
}

#[inline]
unsafe fn com_qi(obj: *mut c_void, iid: &Guid) -> *mut c_void {
    type QiFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
    let f: QiFn = std::mem::transmute(vtbl_fn(obj, 0));
    let mut out: *mut c_void = ptr::null_mut();
    if f(obj, iid, &mut out) >= 0 && !out.is_null() {
        out
    } else {
        ptr::null_mut()
    }
}

#[inline]
unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        type RelFn = unsafe extern "system" fn(*mut c_void) -> u32;
        let f: RelFn = std::mem::transmute(vtbl_fn(obj, 2));
        f(obj);
    }
}

/// Forward owner-draw / submenu initialization messages from `panel_wnd_proc` to the active
/// `IContextMenu2` / `IContextMenu3` so native Explorer shell submenus & icons render perfectly.
pub unsafe fn forward_menu_message(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !ACTIVE_CM3.is_null() {
        type HandleMsg2Fn = unsafe extern "system" fn(
            *mut c_void,
            u32,
            WPARAM,
            LPARAM,
            *mut LRESULT,
        ) -> i32;
        let f: HandleMsg2Fn = std::mem::transmute(vtbl_fn(ACTIVE_CM3, 7));
        let mut res: LRESULT = 0;
        if f(ACTIVE_CM3, msg, wparam, lparam, &mut res) >= 0 {
            return Some(res);
        }
    } else if !ACTIVE_CM2.is_null() {
        type HandleMsgFn = unsafe extern "system" fn(*mut c_void, u32, WPARAM, LPARAM) -> i32;
        let f: HandleMsgFn = std::mem::transmute(vtbl_fn(ACTIVE_CM2, 6));
        if f(ACTIVE_CM2, msg, wparam, lparam) >= 0 {
            return Some(0);
        }
    }
    None
}

/// Display the genuine Windows 11 Explorer shell context menu for `parsing_name` (file path,
/// `.lnk`, `.url`, folder, or `shell:::{CLSID}` virtual item), appending one clean
/// `"Ngăn kéo Icon ▸"` submenu at the bottom for drawer actions.
pub fn show_native_shell_context_menu(
    owner_hwnd: HWND,
    parsing_name: &str,
    screen_pt: POINT,
    drawer_items: &[(u32, &str)],
) -> ShellMenuResult {
    type ShParseDisplayNameFn = unsafe extern "system" fn(
        *const u16,
        *mut c_void,
        *mut *mut c_void,
        u32,
        *mut u32,
    ) -> i32;
    type ShBindToParentFn = unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> i32;
    type IlFreeFn = unsafe extern "system" fn(*mut c_void);
    type GetUiObjectOfFn = unsafe extern "system" fn(
        *mut c_void,
        HWND,
        u32,
        *const *mut c_void,
        *const Guid,
        *mut u32,
        *mut *mut c_void,
    ) -> i32;
    type QueryContextMenuFn = unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
        u32,
        u32,
        u32,
    ) -> i32;
    type InvokeCommandFn = unsafe extern "system" fn(*mut c_void, *const CmInvokeCommandInfo) -> i32;

    unsafe {
        let shell32 = LoadLibraryW(to_wide("shell32.dll").as_ptr());
        if shell32.is_null() {
            return ShellMenuResult::None;
        }
        let (Some(p_parse), Some(p_bind), Some(p_free)) = (
            GetProcAddress(shell32, b"SHParseDisplayName\0".as_ptr()),
            GetProcAddress(shell32, b"SHBindToParent\0".as_ptr()),
            GetProcAddress(shell32, b"ILFree\0".as_ptr()),
        ) else {
            return ShellMenuResult::None;
        };

        let parse: ShParseDisplayNameFn = std::mem::transmute(p_parse);
        let bind_parent: ShBindToParentFn = std::mem::transmute(p_bind);
        let il_free: IlFreeFn = std::mem::transmute(p_free);

        let wide = to_wide(parsing_name);
        let mut pidl: *mut c_void = ptr::null_mut();
        let mut attrs: u32 = 0;
        if parse(wide.as_ptr(), ptr::null_mut(), &mut pidl, 0, &mut attrs) < 0 || pidl.is_null() {
            return ShellMenuResult::None;
        }

        let mut parent_folder: *mut c_void = ptr::null_mut();
        let mut child_pidl: *mut c_void = ptr::null_mut();
        let hr_bind = bind_parent(pidl, &IID_ISHELL_FOLDER, &mut parent_folder, &mut child_pidl);
        if hr_bind < 0 || parent_folder.is_null() || child_pidl.is_null() {
            il_free(pidl);
            return ShellMenuResult::None;
        }

        let mut cm: *mut c_void = ptr::null_mut();
        let get_ui: GetUiObjectOfFn = std::mem::transmute(vtbl_fn(parent_folder, 10));
        let hr_ui = get_ui(
            parent_folder,
            owner_hwnd,
            1,
            &child_pidl,
            &IID_ICONTEXT_MENU,
            ptr::null_mut(),
            &mut cm,
        );
        com_release(parent_folder);

        if hr_ui < 0 || cm.is_null() {
            il_free(pidl);
            return ShellMenuResult::None;
        }

        let menu = CreatePopupMenu();
        if menu.is_null() {
            com_release(cm);
            il_free(pidl);
            return ShellMenuResult::None;
        }

        let qcm: QueryContextMenuFn = std::mem::transmute(vtbl_fn(cm, 3));
        let hr_qcm = qcm(
            cm,
            menu,
            0,
            SHELL_CMD_FIRST,
            SHELL_CMD_LAST,
            CMF_NORMAL | CMF_EXPLORE,
        );
        if hr_qcm < 0 {
            DestroyMenu(menu);
            com_release(cm);
            il_free(pidl);
            return ShellMenuResult::None;
        }

        // Append our clean Drawer submenu right at the bottom
        if !drawer_items.is_empty() {
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            let sub = CreatePopupMenu();
            if !sub.is_null() {
                for &(cid, label) in drawer_items {
                    AppendMenuW(sub, MF_STRING, cid as usize, to_wide(label).as_ptr());
                }
                AppendMenuW(
                    menu,
                    MF_POPUP,
                    sub as usize,
                    to_wide("Ngăn kéo Icon").as_ptr(),
                );
            }
        }

        // Activate IContextMenu2/3 forwarding while menu is displayed
        ACTIVE_CM2 = com_qi(cm, &IID_ICONTEXT_MENU2);
        ACTIVE_CM3 = com_qi(cm, &IID_ICONTEXT_MENU3);

        SetForegroundWindow(owner_hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            screen_pt.x,
            screen_pt.y,
            0,
            owner_hwnd,
            ptr::null(),
        ) as u32;

        let cm3 = ACTIVE_CM3;
        let cm2 = ACTIVE_CM2;
        ACTIVE_CM3 = ptr::null_mut();
        ACTIVE_CM2 = ptr::null_mut();
        com_release(cm3);
        com_release(cm2);

        let result = if cmd == 0 {
            ShellMenuResult::None
        } else if cmd >= SHELL_CMD_FIRST && cmd <= SHELL_CMD_LAST {
            let verb_id = (cmd - SHELL_CMD_FIRST) as usize;
            let ici = CmInvokeCommandInfo {
                cb_size: std::mem::size_of::<CmInvokeCommandInfo>() as u32,
                f_mask: 0,
                hwnd: owner_hwnd,
                lp_verb: verb_id as *const u8,
                lp_parameters: ptr::null(),
                lp_directory: ptr::null(),
                n_show: SW_SHOWNORMAL,
                dw_hot_key: 0,
                h_icon: ptr::null_mut(),
            };
            let inv: InvokeCommandFn = std::mem::transmute(vtbl_fn(cm, 4));
            let _ = inv(cm, &ici);
            ShellMenuResult::ShellCommandInvoked
        } else {
            ShellMenuResult::DrawerCommand(cmd)
        };

        DestroyMenu(menu);
        com_release(cm);
        il_free(pidl);
        result
    }
}
