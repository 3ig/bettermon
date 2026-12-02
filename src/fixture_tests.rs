//! Tests against a synthetic machine (AMD dGPU + Intel iGPU laptop) built as
//! a fake /sys tree, so code paths for hardware we don't own get exercised.
//!
//! All checks live in ONE test because `sys::path` reads `BETTERMON_ROOT`
//! once per process.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

fn w(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn build(root: &Path) {
    let _ = fs::remove_dir_all(root);

    // --- PCI devices -----------------------------------------------------
    let amd = "sys/devices/pci0000:00/0000:03:00.0";
    w(root, &format!("{amd}/vendor"), "0x1002\n");
    w(root, &format!("{amd}/device"), "0x744c\n");
    w(root, &format!("{amd}/gpu_busy_percent"), "37\n");
    w(root, &format!("{amd}/mem_busy_percent"), "12\n");
    w(root, &format!("{amd}/mem_info_vram_used"), &format!("{}\n", 3u64 << 30));
    w(root, &format!("{amd}/mem_info_vram_total"), &format!("{}\n", 24u64 << 30));
    w(root, &format!("{amd}/pp_dpm_sclk"), "0: 500Mhz\n1: 2100Mhz *\n2: 2500Mhz\n");
    w(root, &format!("{amd}/pp_dpm_mclk"), "0: 96Mhz\n1: 1249Mhz *\n");
    let ah = format!("{amd}/hwmon/hwmon5");
    w(root, &format!("{ah}/name"), "amdgpu\n");
    w(root, &format!("{ah}/temp1_input"), "52000\n");
    w(root, &format!("{ah}/temp1_label"), "edge\n");
    w(root, &format!("{ah}/temp2_input"), "68000\n");
    w(root, &format!("{ah}/temp2_label"), "junction\n");
    w(root, &format!("{ah}/power1_average"), "143000000\n");
    w(root, &format!("{ah}/power1_cap"), "339000000\n");
    w(root, &format!("{ah}/fan1_input"), "1350\n");
    w(root, &format!("{ah}/pwm1"), "102\n");
    fs::create_dir_all(root.join("sys/bus/pci/drivers/amdgpu")).unwrap();
    symlink(root.join("sys/bus/pci/drivers/amdgpu"), root.join(amd).join("driver")).unwrap();

    let intel = "sys/devices/pci0000:00/0000:00:02.0";
    w(root, &format!("{intel}/vendor"), "0x8086\n");
    w(root, &format!("{intel}/device"), "0xa7a0\n");
    fs::create_dir_all(root.join("sys/bus/pci/drivers/i915")).unwrap();
    symlink(root.join("sys/bus/pci/drivers/i915"), root.join(intel).join("driver")).unwrap();

    // DRM cards point at the PCI devices like the real thing.
    fs::create_dir_all(root.join("sys/class/drm/card0")).unwrap();
    symlink(root.join(amd), root.join("sys/class/drm/card0/device")).unwrap();
    fs::create_dir_all(root.join("sys/class/drm/card1/gt/gt0")).unwrap();
    symlink(root.join(intel), root.join("sys/class/drm/card1/device")).unwrap();
    w(root, "sys/class/drm/card1/gt_act_freq_mhz", "1100\n");
    w(root, "sys/class/drm/card1/gt_RP0_freq_mhz", "1500\n");
    w(root, "sys/class/drm/card1/gt/gt0/rc6_residency_ms", "1000\n");
    fs::create_dir_all(root.join("sys/class/drm/card0-DP-1")).unwrap(); // connector, must be ignored

    // hwmon class links (the AMD chip shows up here too).
    fs::create_dir_all(root.join("sys/class/hwmon")).unwrap();
    symlink(root.join(&ah), root.join("sys/class/hwmon/hwmon5")).unwrap();

    // pci.ids subset
    w(
        root,
        "usr/share/hwdata/pci.ids",
        "1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t744c  Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]\n\
         8086  Intel Corporation\n\ta7a0  Raptor Lake-P [Iris Xe Graphics]\n",
    );

    // --- Power ------------------------------------------------------------
    let b = "sys/class/power_supply/BAT0";
    w(root, &format!("{b}/type"), "Battery\n");
    w(root, &format!("{b}/scope"), "System\n");
    w(root, &format!("{b}/present"), "1\n");
    w(root, &format!("{b}/status"), "Discharging\n");
    w(root, &format!("{b}/capacity"), "75\n");
    w(root, &format!("{b}/voltage_now"), "12000000\n");
    w(root, &format!("{b}/charge_now"), "3000000\n");
    w(root, &format!("{b}/charge_full"), "4000000\n");
    w(root, &format!("{b}/charge_full_design"), "5000000\n");
    w(root, &format!("{b}/current_now"), "1000000\n");
    w(root, &format!("{b}/cycle_count"), "123\n");
    w(root, &format!("{b}/manufacturer"), "SMP\n");
    w(root, &format!("{b}/model_name"), "L20M3PG1\n");
    w(root, &format!("{b}/technology"), "Li-poly\n");
    w(root, "sys/class/power_supply/AC/type", "Mains\n");
    w(root, "sys/class/power_supply/AC/online", "0\n");
    let m = "sys/class/power_supply/hidpp_battery_1";
    w(root, &format!("{m}/type"), "Battery\n");
    w(root, &format!("{m}/scope"), "Device\n");
    w(root, &format!("{m}/model_name"), "MX Master 3\n");
    w(root, &format!("{m}/capacity"), "40\n");
    w(root, &format!("{m}/status"), "Discharging\n");

    // --- Thermal zones (no k10temp/coretemp hwmon on this machine) --------
    w(root, "sys/class/thermal/thermal_zone0/type", "acpitz\n");
    w(root, "sys/class/thermal/thermal_zone0/temp", "40000\n");
    w(root, "sys/class/thermal/thermal_zone1/type", "x86_pkg_temp\n");
    w(root, "sys/class/thermal/thermal_zone1/temp", "55000\n");
}

#[test]
fn synthetic_laptop_with_amd_and_intel() {
    let root = std::env::temp_dir().join(format!("bettermon-fixture-{}", std::process::id()));
    build(&root);
    // SAFETY: set before any other code in this process reads it.
    unsafe { std::env::set_var("BETTERMON_ROOT", &root) };

    // ---- GPUs ----
    let mut gpus = crate::gpu::Gpus::discover();
    let (first, _) = gpus.sample(false);
    assert_eq!(first.len(), 2, "connector entries must be skipped: {first:#?}");
    let amd = &first[0];
    assert_eq!(amd.vendor, Some(crate::gpu::Vendor::Amd), "discrete GPU sorts first");
    assert_eq!(amd.name, "AMD Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M");
    assert_eq!(amd.id, "0000:03:00.0");
    assert!(!amd.integrated);
    assert_eq!(amd.util, Some(0.37));
    assert_eq!(amd.mem_util, Some(0.12));
    assert_eq!(amd.vram_total, 24 << 30);
    assert_eq!(amd.clock_mhz, Some(2100));
    assert_eq!(amd.max_clock_mhz, Some(2500));
    assert_eq!(amd.mem_clock_mhz, Some(1249));
    assert_eq!(amd.temp, Some(52.0), "edge temperature preferred");
    assert_eq!(amd.power_w, Some(143.0));
    assert_eq!(amd.power_limit_w, Some(339.0));
    assert_eq!(amd.fan_rpm, Some(1350));
    assert_eq!(amd.fan_pct, Some(40));

    let intel = &first[1];
    assert_eq!(intel.vendor, Some(crate::gpu::Vendor::Intel));
    assert_eq!(intel.name, "Intel Iris Xe Graphics");
    assert!(intel.integrated, "bus 00 => integrated");
    assert_eq!(intel.vram_total, 0);
    assert_eq!(intel.clock_mhz, Some(1100));
    assert_eq!(intel.max_clock_mhz, Some(1500));
    assert_eq!(intel.util, None, "needs two samples for RC6 delta");
    // 200 ms pass, GPU idle for 50 ms of them => ~75% busy.
    std::thread::sleep(std::time::Duration::from_millis(200));
    fs::write(root.join("sys/class/drm/card1/gt/gt0/rc6_residency_ms"), "1050\n").unwrap();
    let (second, _) = gpus.sample(false);
    let u = second[1].util.expect("Intel util from RC6");
    assert!((0.6..0.85).contains(&u), "intel util {u}");

    // ---- Battery / AC ----
    let p = crate::power::read();
    assert_eq!(p.ac_online, Some(false));
    assert_eq!(p.batteries.len(), 1, "peripheral (scope=Device) must not count");
    let b = p.main().unwrap();
    assert_eq!(b.name, "SMP L20M3PG1");
    assert!((b.level - 0.75).abs() < 1e-6);
    assert_eq!(b.status, crate::power::Status::Discharging);
    assert!((b.energy_now_wh.unwrap() - 36.0).abs() < 1e-3, "charge * voltage");
    assert!((b.energy_full_wh.unwrap() - 48.0).abs() < 1e-3);
    assert!((b.power_w.unwrap() - 12.0).abs() < 1e-3, "current * voltage");
    assert_eq!(b.time_left_s, Some(3 * 3600));
    assert!((b.health().unwrap() - 0.8).abs() < 1e-3);
    assert_eq!(b.cycles, Some(123));
    assert_eq!(crate::power::fmt_duration(b.time_left_s.unwrap()), "3h 00m");

    // ---- Full sampler on the fake machine ----
    let mut s = crate::sensors::Sampler::new();
    let snap = s.sample(false, None);
    let cpu_t: Vec<_> = snap.temps.iter().filter(|t| t.group == "CPU").collect();
    assert_eq!(cpu_t.len(), 1, "thermal-zone fallback: {:#?}", snap.temps);
    assert_eq!(cpu_t[0].value, 55.0, "x86_pkg_temp beats acpitz");
    assert!(snap.temps.iter().any(|t| t.label == "GPU Edge" && t.group == "GPU"));
    assert!(snap.temps.iter().any(|t| t.label == "GPU Hotspot"));
    assert_eq!(snap.batteries.len(), 1);
    assert_eq!(snap.batteries[0].name, "MX Master 3");
    assert_eq!(snap.gpus.len(), 2);
    assert_eq!(snap.gpu(None).unwrap().vendor, Some(crate::gpu::Vendor::Amd));
    assert_eq!(snap.gpu(Some("0000:00:02.0")).unwrap().vendor, Some(crate::gpu::Vendor::Intel));

    let _ = fs::remove_dir_all(&root);
}
