//! ペンタブレットの筆圧を、WinTabで受け取る。
//!
//! ふだんの筆圧はWindows Inkで届く。ペンタブレットの設定でWindows Inkを切っている人のために、
//! 古くからある方式も選べるようにする。位置はマウスの動きとして届くので、ここでは筆圧だけを読む。

/// 開いている間、筆圧を受け取り続ける。
pub struct Tablet(imp::Context);

impl Tablet {
    /// `window`は、このソフトの窓の番号（HWND）。
    pub fn open(window: isize) -> Result<Self, &'static str> {
        imp::Context::open(window).map(Tablet)
    }
    /// 前に呼んだ時から届いた筆圧（0〜1）。古い順。
    pub fn read(&mut self) -> Vec<f32> {
        self.0.read()
    }
}

/// `window`の中での、今のマウスの位置（画素）。
///
/// ファイルを引いてきている間は、窓にマウスの動きが届かない。どこで離したかを知るために使う。
pub fn pointer(window: isize) -> Option<[i32; 2]> {
    imp::pointer(window)
}

/// 届いた筆圧を、`n`回のペンの動きに割り当てる。2つは別々に届くので、個数の割合で合わせる。
/// 動きの間に1つも届いていなければ`last`を使う。`last`が0なら、ペンではなくマウスとみなす。
pub fn spread(got: &[f32], n: usize, last: f32) -> Vec<Option<f32>> {
    (1..=n).map(|i| if got.is_empty() { Some(last).filter(|&p| p > 0.0) } else { Some(got[(i * got.len()).div_ceil(n) - 1]) }).collect()
}

#[cfg(windows)]
mod imp {
    use std::ffi::{c_int, c_void};

    use libloading::Library;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(at: *mut [i32; 2]) -> c_int;
        fn ScreenToClient(window: isize, at: *mut [i32; 2]) -> c_int;
    }
    pub fn pointer(window: isize) -> Option<[i32; 2]> {
        let mut at = [0; 2];
        // どちらも、渡した2つの数を書き換えるだけ
        unsafe { GetCursorPos(&mut at) != 0 && ScreenToClient(window, &mut at) != 0 }.then_some(at)
    }

    type Open = unsafe extern "system" fn(isize, *mut Setup, c_int) -> isize;
    type Info = unsafe extern "system" fn(u32, u32, *mut c_void) -> u32;
    type Close = unsafe extern "system" fn(isize) -> c_int;
    type Get = unsafe extern "system" fn(isize, c_int, *mut c_void) -> c_int;
    type Queue = unsafe extern "system" fn(isize, c_int) -> c_int;

    /// WinTabの`LOGCONTEXTA`。どの項目も4バイトなので、すき間はできない
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Setup {
        name: [u8; 40],
        options: u32,
        status: u32,
        locks: u32,
        message_base: u32,
        device: u32,
        rate: u32,
        data: u32,
        mode: u32,
        move_mask: u32,
        down_mask: u32,
        up_mask: u32,
        input: [i32; 6],
        output: [i32; 6],
        sense: [u32; 3],
        system_mode: i32,
        system: [i32; 4],
        system_sense: [u32; 2],
    }
    const _: () = assert!(size_of::<Setup>() == 172);

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Axis {
        min: i32,
        max: i32,
        units: u32,
        resolution: u32,
    }

    /// マウスカーソルを動かす、ふだんの設定
    const DEFAULT_SYSTEM: u32 = 4;
    const DEVICES: u32 = 100;
    const PRESSURE_AXIS: u32 = 15;
    const SEND_MESSAGES: u32 = 4;
    const PRESSURE: u32 = 0x400;
    /// 1回に読む数。ペンは1秒に数百回なので、しばらく画面が止まってもあふれない
    const ROOM: usize = 256;

    pub struct Context {
        id: isize,
        max: f32,
        min: f32,
        get: Get,
        close: Close,
        /// 関数を使い終わるまで、DLLを読み込んだままにする
        _dll: Library,
    }

    impl Context {
        pub fn open(window: isize) -> Result<Self, &'static str> {
            const NONE: &str = "ペンタブレットが見つかりません";
            // SAFETY: 関数の形と構造体の並びは、WinTab 1.4の決まりに合わせてある
            unsafe {
                // 作業フォルダに置かれた偽物を読まないよう、Windowsのフォルダだけから探す
                let dll = libloading::os::windows::Library::load_with_flags("wintab32.dll", libloading::os::windows::LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|_| NONE)?;
                let dll = Library::from(dll);
                let missing = |_| "このペンタブレットのドライバーは、WinTabに対応していません";
                let info = *dll.get::<Info>(b"WTInfoA\0").map_err(missing)?;
                let open = *dll.get::<Open>(b"WTOpenA\0").map_err(missing)?;
                let get = *dll.get::<Get>(b"WTPacketsGet\0").map_err(missing)?;
                let queue = *dll.get::<Queue>(b"WTQueueSizeSet\0").map_err(missing)?;
                let close = *dll.get::<Close>(b"WTClose\0").map_err(missing)?;

                if info(0, 0, std::ptr::null_mut()) == 0 {
                    return Err(NONE);
                }
                let mut set: Setup = std::mem::zeroed();
                let mut axis = Axis::default();
                if info(DEFAULT_SYSTEM, 0, (&raw mut set).cast()) as usize != size_of::<Setup>()
                    || info(DEVICES, PRESSURE_AXIS, (&raw mut axis).cast()) == 0
                    || axis.max <= axis.min
                {
                    return Err(NONE);
                }
                set.options &= !SEND_MESSAGES;
                (set.data, set.mode, set.move_mask) = (PRESSURE, 0, PRESSURE);
                let id = open(window, &raw mut set, 1);
                if id == 0 {
                    return Err("ペンタブレットを使い始められませんでした");
                }
                queue(id, ROOM as c_int);
                Ok(Context { id, max: axis.max as f32, min: axis.min as f32, get, close, _dll: dll })
            }
        }

        pub fn read(&mut self) -> Vec<f32> {
            let mut px = [0u32; ROOM];
            // SAFETY: 1つの大きさは筆圧の4バイトだけで、`ROOM`個分の場所を渡している
            let n = unsafe { (self.get)(self.id, ROOM as c_int, px.as_mut_ptr().cast()) };
            px[..(n.max(0) as usize).min(ROOM)].iter().map(|&p| ((p as f32 - self.min) / (self.max - self.min)).clamp(0.0, 1.0)).collect()
        }
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: `open`で得た番号を、1回だけ返す
            unsafe { (self.close)(self.id) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Context;
    pub fn pointer(_: isize) -> Option<[i32; 2]> {
        None
    }
    impl Context {
        pub fn open(_: isize) -> Result<Self, &'static str> {
            Err("WinTabは、Windowsでだけ使えます")
        }
        pub fn read(&mut self) -> Vec<f32> {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressures_are_spread_over_the_moves() {
        assert_eq!(spread(&[0.1, 0.2, 0.3, 0.4], 2, 0.0), [Some(0.2), Some(0.4)]);
        assert_eq!(spread(&[0.1, 0.5], 4, 0.0), [Some(0.1), Some(0.1), Some(0.5), Some(0.5)]);
        assert_eq!(spread(&[0.7], 3, 0.0), [Some(0.7); 3]);
        // 届いていない間は前の強さのまま。ペンを離していれば、マウスとみなす
        assert_eq!(spread(&[], 2, 0.6), [Some(0.6); 2]);
        assert_eq!(spread(&[], 1, 0.0), [None]);
        assert!(spread(&[0.5], 0, 0.5).is_empty());
    }

    /// タブレットのない所でも、落ちずに理由を返す。
    #[test]
    fn opening_without_a_tablet_only_fails() {
        if let Ok(mut t) = Tablet::open(0) {
            t.read();
        }
    }
}
