use std::time::Instant;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfTable, MIB_IFROW, MIB_IFTABLE};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

use crate::win32::to_wide;

const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

#[derive(Debug, Clone, Copy)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub memory_percent: f32,
    pub memory_used_gb: f32,
    pub memory_total_gb: f32,
    pub disk_used_percent: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
}

impl Default for SystemMetrics {
    fn default() -> Self {
        Self {
            cpu_percent: 18.0,
            memory_percent: 46.0,
            memory_used_gb: 7.4,
            memory_total_gb: 16.0,
            disk_used_percent: 58.0,
            net_down_kbps: 420.0,
            net_up_kbps: 85.0,
            battery_percent: Some(88),
            battery_charging: false,
        }
    }
}

pub fn format_speed_short(kbps: f32) -> String {
    if kbps >= 1024.0 {
        format!("{:.1}M", kbps / 1024.0)
    } else if kbps >= 10.0 {
        format!("{:.0}K", kbps)
    } else {
        format!("{:.1}K", kbps.max(0.0))
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub struct SystemMetricsCollector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_net_in: u64,
    prev_net_out: u64,
    prev_net_time: Instant,
    initialized: bool,
}

impl SystemMetricsCollector {
    pub fn new() -> Self {
        let mut c = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            prev_net_in: 0,
            prev_net_out: 0,
            prev_net_time: Instant::now(),
            initialized: false,
        };
        let _ = c.sample();
        c
    }

    pub fn sample(&mut self) -> SystemMetrics {
        let cpu = self.read_cpu();
        let (mem_pct, mem_used_gb, mem_total_gb) = Self::read_memory();
        let disk_pct = Self::read_disk_c();
        let (net_down, net_up) = self.read_network();
        let (bat_pct, bat_chg) = Self::read_battery();

        self.initialized = true;

        SystemMetrics {
            cpu_percent: cpu,
            memory_percent: mem_pct,
            memory_used_gb: mem_used_gb,
            memory_total_gb: mem_total_gb,
            disk_used_percent: disk_pct,
            net_down_kbps: net_down,
            net_up_kbps: net_up,
            battery_percent: bat_pct,
            battery_charging: bat_chg,
        }
    }

    fn read_cpu(&mut self) -> f32 {
        unsafe {
            let mut idle: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
                return 0.0;
            }
            let i = filetime_to_u64(idle);
            let k = filetime_to_u64(kernel);
            let u = filetime_to_u64(user);

            let pct = if self.initialized {
                let d_idle = i.saturating_sub(self.prev_idle);
                let d_kernel = k.saturating_sub(self.prev_kernel);
                let d_user = u.saturating_sub(self.prev_user);
                let total = d_kernel.saturating_add(d_user);
                if total > 0 {
                    let busy = total.saturating_sub(d_idle);
                    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
                } else {
                    0.0
                }
            } else {
                0.0
            };

            self.prev_idle = i;
            self.prev_kernel = k;
            self.prev_user = u;
            pct
        }
    }

    fn read_memory() -> (f32, f32, f32) {
        unsafe {
            let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
            ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut ms) == 0 {
                return (0.0, 0.0, 0.0);
            }
            let total_gb = ms.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let avail_gb = ms.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gb = (total_gb - avail_gb).max(0.0);
            (ms.dwMemoryLoad as f32, used_gb as f32, total_gb as f32)
        }
    }

    fn read_disk_c() -> f32 {
        unsafe {
            let root = to_wide(r"C:\");
            let mut avail: u64 = 0;
            let mut total: u64 = 0;
            let mut free: u64 = 0;
            if GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) == 0 || total == 0 {
                return 0.0;
            }
            let used = total.saturating_sub(free);
            ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
    }

    fn read_network(&mut self) -> (f32, f32) {
        unsafe {
            let mut size: u32 = 0;
            let ret = GetIfTable(std::ptr::null_mut(), &mut size, 0);
            if ret != ERROR_INSUFFICIENT_BUFFER || size == 0 {
                return (0.0, 0.0);
            }
            let mut buf = vec![0u8; size as usize + 64];
            let table_ptr = buf.as_mut_ptr() as *mut MIB_IFTABLE;
            if GetIfTable(table_ptr, &mut size, 0) != 0 {
                return (0.0, 0.0);
            }

            let count = (*table_ptr).dwNumEntries as usize;
            let rows_ptr = (*table_ptr).table.as_ptr();
            let mut total_in: u64 = 0;
            let mut total_out: u64 = 0;

            for idx in 0..count {
                let row: &MIB_IFROW = &*rows_ptr.add(idx);
                if row.dwType == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                total_in = total_in.wrapping_add(row.dwInOctets as u64);
                total_out = total_out.wrapping_add(row.dwOutOctets as u64);
            }

            let now = Instant::now();
            let dt = now.duration_since(self.prev_net_time).as_secs_f64();
            let (down, up) = if self.initialized && dt > 0.05 {
                let din = total_in.wrapping_sub(self.prev_net_in);
                let dout = total_out.wrapping_sub(self.prev_net_out);
                // Guard against counter wrap/reset spikes
                let d_kbps = if din < 10_000_000_000 {
                    (din as f64 / 1024.0 / dt) as f32
                } else {
                    0.0
                };
                let u_kbps = if dout < 10_000_000_000 {
                    (dout as f64 / 1024.0 / dt) as f32
                } else {
                    0.0
                };
                (d_kbps, u_kbps)
            } else {
                (0.0, 0.0)
            };

            self.prev_net_in = total_in;
            self.prev_net_out = total_out;
            self.prev_net_time = now;
            (down, up)
        }
    }

    fn read_battery() -> (Option<u8>, bool) {
        unsafe {
            let mut sps: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut sps) == 0 {
                return (None, false);
            }
            if sps.BatteryLifePercent > 100 || (sps.BatteryFlag & 128) != 0 {
                return (None, false);
            }
            let charging = sps.ACLineStatus == 1 || (sps.BatteryFlag & 8) != 0;
            (Some(sps.BatteryLifePercent), charging)
        }
    }
}
