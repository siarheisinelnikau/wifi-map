use serde::{Deserialize, Serialize};
use std::{mem::size_of, path::PathBuf, ptr};
use wifi_map::persistence;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
        MonitorFromRect,
    },
    UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
};
use winit::{
    platform::windows::MonitorHandleExtWindows,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub const MIN_WIDTH: f64 = 720.0;
pub const MIN_HEIGHT: f64 = 500.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Bounds {
    fn size(self) -> Option<(i32, i32)> {
        let width = self.right.checked_sub(self.left)?;
        let height = self.bottom.checked_sub(self.top)?;
        (width > 0 && height > 0).then_some((width, height))
    }

    fn fit(self, area: Self, scale_from: f64, scale_to: f64) -> Option<Self> {
        let (width, height) = self.size()?;
        let (available_width, available_height) = area.size()?;
        let scaled = |size: i32, minimum: f64, available: i32| {
            ((f64::from(size) / scale_from * scale_to).round() as i32)
                .max((minimum * scale_to).round() as i32)
                .min(available)
        };
        let width = scaled(width, MIN_WIDTH, available_width);
        let height = scaled(height, MIN_HEIGHT, available_height);
        let left = self.left.clamp(area.left, area.right - width);
        let top = self.top.clamp(area.top, area.bottom - height);
        Some(Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        })
    }

    fn win32(self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

impl From<RECT> for Bounds {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
struct SavedWindow {
    bounds: Bounds,
    scale: f64,
    maximized: bool,
}

impl SavedWindow {
    fn valid(self) -> bool {
        self.bounds.size().is_some() && (0.5..=8.0).contains(&self.scale)
    }

    fn from_window(window: &Window) -> Option<Self> {
        let position = window.outer_position().ok()?;
        let size = window.outer_size();
        let bounds = Bounds {
            left: position.x,
            top: position.y,
            right: position.x.checked_add(i32::try_from(size.width).ok()?)?,
            bottom: position.y.checked_add(i32::try_from(size.height).ok()?)?,
        };
        let saved = Self {
            bounds,
            scale: window.scale_factor(),
            maximized: false,
        };
        saved.valid().then_some(saved)
    }
}

pub struct Placement {
    path: PathBuf,
    original: Option<SavedWindow>,
    last_normal: Option<SavedWindow>,
    workspace_shown: bool,
}

impl Placement {
    pub fn restore(window: &Window) -> Self {
        let path = persistence::preferences_path().with_file_name("window.json");
        let original = persistence::read_bounded(&path, 4_096)
            .ok()
            .and_then(|data| serde_json::from_slice::<SavedWindow>(&data).ok())
            .filter(|saved| saved.valid());
        let mut last_normal = original.or_else(|| SavedWindow::from_window(window));
        if let Some(saved) = &mut last_normal {
            if let Some((area, scale)) = work_area(window, saved.bounds, MONITOR_DEFAULTTONEAREST)
                && let Some(bounds) = saved.bounds.fit(area, saved.scale, scale)
                && place_window(window, bounds)
            {
                saved.bounds = bounds;
                saved.scale = scale;
            }
            window.set_maximized(saved.maximized);
        }
        Self {
            path,
            original,
            last_normal,
            workspace_shown: false,
        }
    }

    pub fn workspace_presented(&mut self, window: &Window) {
        if !self.workspace_shown {
            self.workspace_shown = true;
            self.observe(window);
        }
    }

    pub fn observe(&mut self, window: &Window) {
        if !self.workspace_shown
            || window.is_visible() != Some(true)
            || window.is_minimized() == Some(true)
        {
            return;
        }
        if window.is_maximized() {
            if let Some(saved) = &mut self.last_normal {
                saved.maximized = true;
            }
        } else if let Some(saved) = SavedWindow::from_window(window)
            && !monitor_for(saved.bounds, MONITOR_DEFAULTTONULL).is_null()
        {
            self.last_normal = Some(saved);
        }
    }

    pub fn save(&mut self, window: &Window) {
        if !self.workspace_shown {
            return;
        }
        self.observe(window);
        let Some(mut saved) = self.last_normal else {
            return;
        };
        let Some((area, scale)) = work_area(window, saved.bounds, MONITOR_DEFAULTTONULL) else {
            return;
        };
        let Some(bounds) = saved.bounds.fit(area, saved.scale, scale) else {
            return;
        };
        saved.bounds = bounds;
        saved.scale = scale;
        if Some(saved) != self.original
            && let Ok(json) = serde_json::to_vec_pretty(&saved)
        {
            if let Some(parent) = self.path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = persistence::atomic_write(&self.path, &json);
        }
    }
}

fn work_area(window: &Window, bounds: Bounds, flags: u32) -> Option<(Bounds, f64)> {
    let display = monitor_for(bounds, flags);
    if display.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The monitor came from MonitorFromRect and info has the required size.
    if unsafe { GetMonitorInfoW(display, &mut info) } == 0 {
        return None;
    }
    let scale = window
        .available_monitors()
        .find(|monitor| monitor.hmonitor() as usize == display as usize)
        .map_or_else(|| window.scale_factor(), |monitor| monitor.scale_factor());
    Some((info.rcWork.into(), scale))
}

fn monitor_for(bounds: Bounds, flags: u32) -> windows_sys::Win32::Graphics::Gdi::HMONITOR {
    // SAFETY: MonitorFromRect reads a live RECT and does not retain its address.
    unsafe { MonitorFromRect(&bounds.win32(), flags) }
}

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

/// Keeps a shown window off the screen until `cloaked` is cleared. Windows paints a new window
/// white until its first frame arrives; a cloaked window can present that frame first.
pub fn cloak(window: &Window, cloaked: bool) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    let value = i32::from(cloaked);
    // SAFETY: The HWND belongs to the live winit Window on this UI thread, and DWM copies the
    // BOOL it reads from this live stack variable.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK as u32,
            (&value as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}

fn place_window(window: &Window, bounds: Bounds) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let Some((width, height)) = bounds.size() else {
        return false;
    };
    // SAFETY: The HWND belongs to the live winit Window on this UI thread.
    unsafe {
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            bounds.left,
            bounds.top,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn bounds(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
        Bounds {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn negative_position_and_destination_dpi_are_preserved_inside_work_area() {
        let secondary = bounds(-1920, -160, 0, 880);
        let saved = bounds(-1850, -50, -900, 600);
        assert_eq!(
            saved.fit(secondary, 1.0, 1.25),
            Some(bounds(-1850, -50, -662, 763))
        );
    }

    #[test]
    fn disconnected_monitor_and_taskbar_leave_full_window_visible() {
        let area = bounds(0, 50, 900, 640);
        let saved = bounds(-4_000, -300, -2_000, 850);
        assert_eq!(saved.fit(area, 1.0, 1.0), Some(area));
    }

    #[test]
    fn malformed_bounds_are_rejected_and_small_bounds_gain_minimum_size() {
        let area = bounds(0, 0, 1280, 700);
        assert!(bounds(10, 10, 9, 60).fit(area, 1.0, 1.0).is_none());
        assert!(
            bounds(i32::MIN, 0, i32::MAX, 700)
                .fit(area, 1.0, 1.0)
                .is_none()
        );
        assert_eq!(
            bounds(1200, 650, 1220, 660).fit(area, 1.0, 1.0),
            Some(bounds(560, 200, 1280, 700))
        );
    }
}
