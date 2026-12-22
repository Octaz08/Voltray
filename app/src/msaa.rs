//! What a screen reader (Narrator, NVDA, JAWS) reads in Voltray's own windows.
//! They're drawn by hand, so Windows sees only a picture: this answers
//! WM_GETOBJECT with the list of a11y.rs, one simple element per text or
//! control (Microsoft Active Accessibility, which UI Automation reads too).
//! Nothing here runs until a program asks for it.

use crate::a11y::{Node, Role};
use crate::i18n::tr;
use windows::core::{implement, Error, Interface, Result, BSTR, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{DISP_E_MEMBERNOTFOUND, E_FAIL, E_INVALIDARG, E_NOTIMPL, HWND, LRESULT, POINT, S_FALSE, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, IDispatch, IDispatch_Impl, ITypeInfo, CLSCTX_INPROC_SERVER, DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;

const OBJID_WINDOW: u32 = 0;
const OBJID_CLIENT: i32 = -4;
const EVENT_OBJECT_REORDER: u32 = 0x8004;
const EVENT_OBJECT_FOCUS: u32 = 0x8005;
const EVENT_OBJECT_STATECHANGE: u32 = 0x800A;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
const EVENT_OBJECT_VALUECHANGE: u32 = 0x800E;
const STATE_CHECKED: u32 = 0x10;
const STATE_FOCUSED: u32 = 0x4;
const STATE_SELECTED: u32 = 0x2;
const STATE_READONLY: u32 = 0x40;
const STATE_OFFSCREEN: u32 = 0x10000;
const STATE_FOCUSABLE: u32 = 0x100000;
const STATE_HASPOPUP: u32 = 0x4000_0000;

/// A window that can be read: what's in it, asked each time.
#[derive(Clone, Copy)]
pub struct Source {
    pub count: fn() -> usize,
    pub item: fn(usize) -> Option<Item>,
    pub focus: fn() -> Option<usize>,
    /// Do what a click does (later: the caller waits for this to return).
    pub act: fn(usize),
}

/// A node, without what a click on it means.
#[derive(Clone, PartialEq)]
pub struct Item {
    rect: (i32, i32, i32, i32),
    role: Role,
    name: String,
    on: bool,
    value: String,
    acts: bool,
}

impl<H> From<&Node<H>> for Item {
    fn from(n: &Node<H>) -> Item {
        let r = n.rect;
        Item { rect: (r.x as i32, r.y as i32, r.w as i32, r.h as i32), role: n.role, name: n.name.clone(), on: n.on, value: n.value.clone(), acts: n.hit.is_some() }
    }
}

#[implement(IAccessible, Agile = false)]
struct Reader {
    hwnd: isize,
    source: Source,
}

/// The answer to WM_GETOBJECT: None when it's not about the window's inside.
pub fn answer(hwnd: *mut core::ffi::c_void, wp: usize, lp: isize, source: Source) -> Option<isize> {
    if lp as i32 != OBJID_CLIENT {
        return None;
    }
    let reader: IAccessible = Reader { hwnd: hwnd as isize, source }.into();
    let LRESULT(r) = unsafe { LresultFromObject(&IAccessible::IID, WPARAM(wp), &reader) };
    Some(r)
}

fn notify(hwnd: *mut core::ffi::c_void, event: u32, child: i32) {
    unsafe { NotifyWinEvent(event, HWND(hwnd), OBJID_CLIENT, child) };
}

/// The keyboard went to item `i`.
pub fn focused(hwnd: *mut core::ffi::c_void, i: usize) {
    notify(hwnd, EVENT_OBJECT_FOCUS, i as i32 + 1);
}

/// Something else is in the window now.
pub fn rebuilt(hwnd: *mut core::ffi::c_void) {
    notify(hwnd, EVENT_OBJECT_REORDER, 0);
}

/// Item `i`, where the keyboard is, changed.
pub fn changed(hwnd: *mut core::ffi::c_void, i: usize, was: &Item, is: &Item) {
    let child = i as i32 + 1;
    if was.on != is.on {
        notify(hwnd, EVENT_OBJECT_STATECHANGE, child);
    }
    if was.value != is.value {
        notify(hwnd, EVENT_OBJECT_VALUECHANGE, child);
    }
    if was.name != is.name {
        notify(hwnd, EVENT_OBJECT_NAMECHANGE, child);
    }
}

/// A name for a real Windows control (the name box has no label of its own).
pub fn name_control(hwnd: *mut core::ffi::c_void, name: &str) {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe {
        if let Ok(s) = CoCreateInstance::<_, IAccPropServices>(&CLSID_AccPropServices, None, CLSCTX_INPROC_SERVER) {
            let _ = s.SetHwndPropStr(HWND(hwnd), OBJID_CLIENT as u32, 0, PROPID_ACC_NAME, PCWSTR(w.as_ptr()));
        }
    }
}

fn fail<T>(code: HRESULT) -> Result<T> {
    Err(Error::from_hresult(code))
}

/// The number in a VARIANT (read here: the ready-made way loads propsys.dll).
fn number(v: &VARIANT) -> Option<i32> {
    unsafe {
        let v = &v.Anonymous.Anonymous;
        (v.vt == VT_I4).then(|| v.Anonymous.lVal)
    }
}

impl Reader_Impl {
    /// Which item (None: the window itself).
    fn child(&self, v: &VARIANT) -> Result<Option<Item>> {
        match number(v) {
            Some(0) => Ok(None),
            Some(i) if i > 0 => (self.source.item)(i as usize - 1).map(Some).ok_or_else(|| Error::from_hresult(E_INVALIDARG)),
            _ => fail(E_INVALIDARG),
        }
    }

    fn client(&self) -> (POINT, (i32, i32)) {
        let mut at = POINT { x: 0, y: 0 };
        let mut r = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.hwnd as _, &mut at as *mut POINT as *mut _);
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(self.hwnd as _, &mut r);
        }
        (at, (r.right, r.bottom))
    }
}

impl IDispatch_Impl for Reader_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        fail(E_NOTIMPL)
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        fail(E_NOTIMPL)
    }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        fail(E_NOTIMPL)
    }
}

#[allow(non_snake_case)]
impl IAccessible_Impl for Reader_Impl {
    fn accParent(&self) -> Result<IDispatch> {
        let mut p = std::ptr::null_mut();
        unsafe {
            AccessibleObjectFromWindow(HWND(self.hwnd as _), OBJID_WINDOW, &IDispatch::IID, &mut p)?;
            if p.is_null() {
                return fail(E_FAIL);
            }
            Ok(IDispatch::from_raw(p))
        }
    }
    fn accChildCount(&self) -> Result<i32> {
        Ok((self.source.count)() as i32)
    }
    fn get_accChild(&self, _: &VARIANT) -> Result<IDispatch> {
        // Every item is a simple element of this object.
        fail(S_FALSE)
    }
    fn get_accName(&self, child: &VARIANT) -> Result<BSTR> {
        Ok(self.child(child)?.map_or_else(|| BSTR::from("Voltray"), |i| BSTR::from(i.name.as_str())))
    }
    fn get_accValue(&self, child: &VARIANT) -> Result<BSTR> {
        match self.child(child)? {
            Some(i) if !i.value.is_empty() => Ok(BSTR::from(i.value.as_str())),
            _ => fail(DISP_E_MEMBERNOTFOUND),
        }
    }
    fn get_accDescription(&self, _: &VARIANT) -> Result<BSTR> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn get_accRole(&self, child: &VARIANT) -> Result<VARIANT> {
        let role = match self.child(child)?.map(|i| i.role) {
            None => ROLE_SYSTEM_CLIENT,
            Some(Role::Text) => ROLE_SYSTEM_STATICTEXT,
            Some(Role::Button) => ROLE_SYSTEM_PUSHBUTTON,
            Some(Role::Link) => ROLE_SYSTEM_LINK,
            Some(Role::Check) => ROLE_SYSTEM_CHECKBUTTON,
            Some(Role::Radio) => ROLE_SYSTEM_RADIOBUTTON,
            Some(Role::Menu) => ROLE_SYSTEM_BUTTONMENU,
            Some(Role::Slider) => ROLE_SYSTEM_SLIDER,
            Some(Role::Edit) => ROLE_SYSTEM_TEXT,
        };
        Ok(VARIANT::from(role as i32))
    }
    fn get_accState(&self, child: &VARIANT) -> Result<VARIANT> {
        let Some(i) = self.child(child)? else { return Ok(VARIANT::from(STATE_FOCUSABLE as i32)) };
        let mut s = if i.acts { STATE_FOCUSABLE } else { STATE_READONLY };
        if i.on {
            s |= if i.role == Role::Link { STATE_SELECTED } else { STATE_CHECKED };
        }
        if i.role == Role::Menu {
            s |= STATE_HASPOPUP;
        }
        let me = number(child).unwrap_or(0) as usize;
        if (self.source.focus)().is_some_and(|f| f + 1 == me) {
            s |= STATE_FOCUSED;
        }
        let (_, (_, h)) = self.client();
        if i.rect.1 + i.rect.3 <= 0 || i.rect.1 >= h {
            s |= STATE_OFFSCREEN;
        }
        Ok(VARIANT::from(s as i32))
    }
    fn get_accHelp(&self, _: &VARIANT) -> Result<BSTR> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn get_accHelpTopic(&self, _: *mut BSTR, _: &VARIANT) -> Result<i32> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn get_accKeyboardShortcut(&self, _: &VARIANT) -> Result<BSTR> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn accFocus(&self) -> Result<VARIANT> {
        Ok((self.source.focus)().map_or_else(VARIANT::default, |i| VARIANT::from(i as i32 + 1)))
    }
    fn accSelection(&self) -> Result<VARIANT> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn get_accDefaultAction(&self, child: &VARIANT) -> Result<BSTR> {
        match self.child(child)? {
            Some(i) if i.acts && !matches!(i.role, Role::Slider | Role::Edit) => Ok(BSTR::from(tr("Press"))),
            _ => fail(DISP_E_MEMBERNOTFOUND),
        }
    }
    fn accSelect(&self, _: i32, _: &VARIANT) -> Result<()> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn accLocation(&self, x: *mut i32, y: *mut i32, w: *mut i32, h: *mut i32, child: &VARIANT) -> Result<()> {
        let (at, size) = self.client();
        let r = self.child(child)?.map_or((0, 0, size.0, size.1), |i| i.rect);
        if [x, y, w, h].iter().any(|p| p.is_null()) {
            return fail(E_INVALIDARG);
        }
        unsafe {
            *x = at.x + r.0;
            *y = at.y + r.1;
            *w = r.2;
            *h = r.3;
        }
        Ok(())
    }
    fn accNavigate(&self, _: i32, _: &VARIANT) -> Result<VARIANT> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn accHitTest(&self, x: i32, y: i32) -> Result<VARIANT> {
        let (at, size) = self.client();
        let (x, y) = (x - at.x, y - at.y);
        if x < 0 || y < 0 || x >= size.0 || y >= size.1 {
            return fail(S_FALSE);
        }
        // The smallest one there: a card's "..." is on the card.
        let on = |r: (i32, i32, i32, i32)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3;
        let found = (0..(self.source.count)())
            .filter_map(|i| (self.source.item)(i).map(|it| (i, it.rect)))
            .filter(|(_, r)| on(*r))
            .min_by_key(|(_, r)| r.2 as i64 * r.3 as i64);
        Ok(VARIANT::from(found.map_or(0, |(i, _)| i as i32 + 1)))
    }
    fn accDoDefaultAction(&self, child: &VARIANT) -> Result<()> {
        match self.child(child)? {
            Some(i) if i.acts => {
                (self.source.act)(number(child).unwrap_or(1) as usize - 1);
                Ok(())
            }
            _ => fail(DISP_E_MEMBERNOTFOUND),
        }
    }
    fn put_accName(&self, _: &VARIANT, _: &BSTR) -> Result<()> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
    fn put_accValue(&self, _: &VARIANT, _: &BSTR) -> Result<()> {
        fail(DISP_E_MEMBERNOTFOUND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub_draw::Rect;

    const SOURCE: Source = Source {
        count: || 2,
        item: |i| {
            let node = |role, name: &str, on, value: &str, hit| Node { rect: Rect { x: 10.0, y: 20.0 * i as f32, w: 100.0, h: 20.0 }, role, name: name.into(), on, value: value.into(), nav: false, hit };
            match i {
                0 => Some(Item::from(&node(Role::Text, "Alerts", false, "", None::<u8>))),
                1 => Some(Item::from(&node(Role::Check, "Quiet in games", true, "", Some(1)))),
                _ => None,
            }
        },
        focus: || Some(1),
        act: |_| {},
    };

    #[test]
    fn says_what_is_there() {
        let a: IAccessible = Reader { hwnd: 0, source: SOURCE }.into();
        let v = |i: i32| VARIANT::from(i);
        unsafe {
            assert_eq!(a.accChildCount().unwrap(), 2);
            assert_eq!(a.get_accName(&v(0)).unwrap(), "Voltray");
            assert_eq!(a.get_accName(&v(2)).unwrap(), "Quiet in games");
            assert_eq!(number(&a.get_accRole(&v(2)).unwrap()).unwrap(), ROLE_SYSTEM_CHECKBUTTON as i32);
            let state = number(&a.get_accState(&v(2)).unwrap()).unwrap() as u32;
            assert_eq!(state & (STATE_CHECKED | STATE_FOCUSED | STATE_FOCUSABLE), STATE_CHECKED | STATE_FOCUSED | STATE_FOCUSABLE);
            assert_eq!(number(&a.accFocus().unwrap()).unwrap(), 2);
            assert!(a.get_accName(&v(3)).is_err() && a.get_accDefaultAction(&v(1)).is_err());
            assert!(a.accDoDefaultAction(&v(2)).is_ok());
        }
    }
}
